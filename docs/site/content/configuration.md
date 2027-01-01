# 使用 Luau 配置

## 配置文件与生效范围

Pebrel 使用 **Luau** 作为可编程配置语言，新建配置文件为 `pebrel.luau`，同时兼容发现已有的 `pebrel.lua` 文件名。

在 `pebrel.luau` 中，除了设置启动窗口行列尺寸、字体、颜色、默认 Shell 和环境变量外，还可以通过 `config.ui` 设置原生界面默认值（如 `inline_shell_tab` 行内补全选项），通过 `config.shaders` 配置背景与终端着色器，或在配置文件中使用 `SendString` 绑定显式发送字符串的终端快捷键。

**优先级规则**：设置界面中已经保存的选项优先于 `pebrel.luau` 中对应的 `config.ui` / `config.shaders` 默认值；如果需要让脚本中的值生效，清除或删除设置界面对应的已保存项即可。修改 `pebrel.luau` 中的 `config.ui` 与 `config.shaders` 后，重启 Pebrel 生效。

## 初始化与检查

```sh
pebrel config init --language zh-CN
pebrel config check
```

第一条命令会生成带简体中文注释的 `pebrel.luau` 模板（默认不覆盖已有文件）；第二条命令用于校验语法和字段拼写。重载失败时，Pebrel 会继续保留上一份有效配置。

检查指定路径的配置文件：

```sh
pebrel config check --config-file /path/to/pebrel.luau
```

检查命令不需要打开应用窗口。

## 常用配置示例

### 设置启动窗口尺寸

```lua
local pebrel = require 'pebrel'
local config = pebrel.config_builder()

config.window = {
    dimensions = { columns = 120, lines = 32 },
}

return config
```

### 设置原生界面默认值（`config.ui`）

```lua
config.ui = {
    theme = 'Nord',
    font_size = 16,
    ui_font_size = 13,
    tabs_position = 'sidebar',
    sidebar_width = 230,
    density = 'compact',
    opacity = 0.96,
    blur = 'none',
    tab_bar_opacity = 0.92,
    pane_card_radius = 10,
    pane_card_gutter = 6,
    pane_card_shadow = true,
    pane_card_divider = 1,
    cursor_motion = 'smooth',
    scroll_speed = 1.0,
    scrollbar_visibility = 'hover',
    background_image = 'wallpapers/background.png',
    background_image_opacity = 0.38,
}
```

### 配置背景与终端着色器（`config.shaders`）

路径相对配置文件所在目录，仅填写路径不会自动启用效果：

```lua
config.shaders = {
    background = {
        enabled = true,
        path = 'shaders/background.glsl',
        speed = 1.0,
        frame_rate = 20,
        parameter = 0.5,
    },
    terminal = {
        enabled = true,
        paths = { 'shaders/scanlines.frag' },
        animation = 'focused',
        speed = 1.0,
        frame_rate = 20,
        parameters = { 0.4, 0.0, 0.0, 0.0 },
    },
}
```

### 按模块拆分配置

大型配置可以拆分成同目录下的多个 `.luau` 文件，例如把配色放进 `theme.luau` 后再引入：

```lua
local theme = require 'theme'
config.colors = theme
```

通过 `require` 加载的同目录模块会自动加入热重载监视列表。

## 配置目录

| 系统 | 标准目录 |
| --- | --- |
| Windows | `%APPDATA%\Pebrel` |
| macOS | `~/Library/Application Support/Pebrel` |
| Linux | `$XDG_CONFIG_HOME/pebrel`，未设置时为 `~/.config/pebrel` |

环境变量、便携配置或命令行参数可能指定其他位置。注意：应用设置界面生成的偏好文件与 `pebrel.luau` 格式不同，不能直接互相粘贴。

## 注意事项

- 脚本使用 Luau 语法和标准库，不保证与 Lua 5.4 全量兼容。
- 配置文件中的列表如果需要为空，请使用 `pebrel.array()`，不要写成普通空表 `{}`。
- `pebrel.luau` 不会注册额外的启动别名；自定义 Shell 启动入口请在设置界面的 Profile 中配置。
- 使用他人分享的配置脚本前，请先通读内容再运行检查与加载。

更多实用片段见[常用配置示例](/docs/config-examples/)。

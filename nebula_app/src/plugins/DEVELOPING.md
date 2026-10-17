# 插件开发手册

这份手册面向插件作者，不要求阅读终端核心源码。先完成一个有明确输出的本地插件，
再查询对应能力的参考；不要通过内部类型或未公开 Runtime 方法猜测可用接口。

## 1. 先确认当前可用范围

| 能力 | 当前状态 |
| --- | --- |
| 本地包检查、原生命令、Lua 命令 | 已实现 |
| 独立 Wasm 纯数据命令 | 接入与验证中，尚未随发行包交付 |
| 插件安装、更新、正式市场发布 | 尚未开放 |
| UI、视觉效果、Markdown、编辑器和 SSH 监控扩展 | 已确认产品范围，接口尚未开放 |

外观类明确属于插件范围。产品已有功能的 Bug、终端核心和公共接口的修改走产品 PR；
完整分工见 [扩展边界](BOUNDARIES.md)。某项能力尚未开放时，应提出扩展点需求，
而不是通过加载私有模块、执行系统命令或改写核心状态实现。

## 2. 第一个本地插件：不依赖网络或运行中的终端

下面使用已实现的 Lua 兼容入口了解清单、参数和返回值。它不代表未来市场必须采用
Lua；正式功能插件的执行方向为独立 Wasm。这个例子不需要 API 密钥，也不调用宿主能力。

创建目录 `hello-plugin`，包含两个 UTF-8 文件：

```text
hello-plugin/
  plugin.toml
  init.lua
```

`plugin.toml`：

```toml
manifest_version = 1
api_version = 1
id = "example.hello"
name = "Hello Plugin"
version = "0.1.0"
entry = "init.lua"

[[commands]]
id = "greet"
title = "生成问候语"
handler = "greet"
params = { name = "世界" }
```

`init.lua`：

```lua
return {
    greet = function(ctx, args)
        assert(type(args.name) == "string", "name must be a string")
        return { message = "你好，" .. args.name }
    end,
}
```

使用带有插件命令入口的 `pebrel` 开发构建运行：

```text
pebrel plugin check hello-plugin --pretty
pebrel plugin run hello-plugin greet --pretty
```

第一条检查清单与路径，不执行 Lua。第二条执行后，JSON 中应出现：

```json
{
  "ok": true,
  "result": {
    "plugin": "example.hello",
    "command": "greet",
    "execution": {
      "result": { "message": "你好，世界" },
      "engine": "lua"
    }
  }
}
```

上面省略了执行统计字段，便于辨认业务结果。`--args` 接受一个 JSON 对象，用来覆盖
命令的默认参数；引号转义由所用 shell 决定。修改 Lua 后重新执行 `run` 即可，不需要
重新构建宿主。当前没有常驻插件或自动热重载。

### 主动观察一次失败

把 handler 改成调用未声明的宿主方法，再执行 `run`。应得到 `ok: false`、非零退出码
和 `permission_denied`，而不是关闭窗口、发送输入或悄悄成功。
把未开放方法加入自己的 `permissions` 后，`check` 也会返回
`unsupported_plugin_capability`。声明需求不是给自己授权。

## 3. 清单参考

| 字段 | 含义 |
| --- | --- |
| `manifest_version` | 清单格式版本，当前为 1 |
| `api_version` | 插件 API 版本，当前为 1 |
| `id` | 稳定插件标识；小写字母开头，使用小写字母、数字、点、下划线或连字符 |
| `name` / `version` | 名称与包版本元数据；当前包版本不解释为依赖范围 |
| `engine` | 开发分支中的执行引擎选择；默认 `lua`，`wasm` 使用独立执行器 |
| `entry` | 包内相对入口路径，使用 `/`，不使用越界路径、链接或其他根目录 |
| `permissions` | 所请求的具体宿主方法；受宿主公开范围约束，不是用户授权记录 |
| `commands` | 至少一个命令；每项包含 `id`、`title`，可带对象形式的默认 `params` |
| `commands[].method` | 原生命令调用的宿主方法，与 `handler` 二选一 |
| `commands[].handler` | 入口导出的函数名，与 `method` 二选一 |

调用原生命令不创建插件 VM。当前已开放方法以 `plugin check` 返回的
`result.host_runtime_methods` 为准；不要把一般 Runtime 的能力列表当成插件权限。
未知字段、重复命令、无效版本和不支持的权限都会明确报错。

## 4. Lua 输入输出与宿主请求

入口返回命令函数表。函数接收 `(ctx, args)`，返回一个 JSON 兼容值。

- `args`：命令默认参数与 `--args` 合并后的对象。
- `ctx.runtime.call(method, params)`：请求明确开放且已声明的宿主方法。
- `ctx.null`：JSON null。
- `ctx.array()`：需要明确表达空数组时使用；普通空 table 表达对象。
- 数组使用连续整数下标；混合键、稀疏数组、循环引用、非 UTF-8 字符串等返回错误。

当前没有通用 `io`、`os`、`require` 或自由模块加载。具体数据、指令和内存约束见
[执行合同](README.md#resource-and-execution-budgets)。错误和超时不撤销已经完成的外部操作。

## 5. Wasm 开发路径（接入中）

独立执行器与源代码可见的 WAT 示例位于本仓库；其当前状态、构建要求和数据协议见
[执行器说明](../../../nebula_plugin_host/README.md)。在验证和发行包支持落地前，
不将这条路径视为已发布的市场开发接口。

正式编写 Wasm 时可使用维护中的 [Extism PDK](https://docs.rs/extism-pdk/1.4.1/extism_pdk/)，
不需要自行实现二进制传输。平台的宿主能力契约仍由本项目定义：第三方框架支持某个
接口，不代表本宿主已经开放该接口。当前 Wasm 切片只处理传入数据，不提供 SSH、文件、
网络、进程或产品 Runtime 回调。

## 6. 注册、资源与取消

当前每次 `run` 是一个独立调用；不要把其状态当成常驻插件状态。
未来的界面、事件、监控订阅必须明确归属于某个插件实例，并随其停用或卸载清理。
定时器、连接和监听器的清理不包含关闭用户的终端会话。

依赖声明、用户授权和生命周期是不同概念：依赖某项能力不授予访问权限；
权限可撤销，依赖或目标失效时旧任务应结束，而不是自动改用另一个终端或连接。
当前没有已发布的 `on`、`effect`、`subscribe` 或热替换 API，请勿直接套用其他框架的接口名。

## 7. 检查、调试与交付

按顺序检查：

1. `plugin check`：格式、版本、声明能力、入口路径和大小。
2. `plugin run`：真实输入、业务输出、错误和退出码。
3. 使用无权限、无效参数或失效目标验证失败路径；测试不要访问真实凭证或重要用户数据。
4. 发布时包含说明、许可证、固定版本、源码/依赖锁定记录及可追溯的构建产物。

常见错误：

| 错误 | 排查方向 |
| --- | --- |
| `unsupported_plugin_capability` | 请求的方法尚未对插件开放；不要用其他方法名绕行 |
| `permission_denied` | 当前调用不符合包的声明或宿主权限要求 |
| `invalid_entry_path` | 检查相对路径及 `/` 分隔符 |
| `invalid_lua_entry` | Lua 入口应返回命令函数表 |
| `plugin_timeout` | 检查循环、调用耗时及本次显式设置的超时 |
| `payload_limit` | 检查结果深度、节点数和累计文本量 |

`check` 通过不等于安全审核通过。正式市场采用自动检查加人工审核，审核绑定最终
版本产物；目前尚无公开发布命令。社区仓库将承载教程、模板与收录流程，主仓库维护
宿主 API 契约和少量可验证样例。插件自己的缺陷通过插件更新修复，宿主缺陷通过产品 PR。

## 8. 文档与接口同步

作者文档按“可运行入门 → 能力教程 → API 参考 → 生命周期与错误 → 交付”组织。
文档只描述本项目的接口、包格式和能力边界，不以其他产品的术语或行为补充缺失契约。

每个新扩展点应随实现提供完整样例、调用条件、预期结果、失败表现和清理语义。
API 参考跟随真实类型与能力声明维护；示意片段要明确标注，不混充可复制运行的教程。
尚未开放的能力不写虚构方法名，也不要求作者通过内部源码补全缺失契约。

插件自身也按小步方式维护：修复缺陷、新增功能与纯重构分开说明；纯重构保持已公布的
输入输出、权限及资源清理合同。需要迁移实现时，逐条切换真实调用并移除过时实现，
不长期保留两套竞争状态。宿主扩展点的重构与迁移规则见 [扩展边界](BOUNDARIES.md#9-持续演进与存量重构)。

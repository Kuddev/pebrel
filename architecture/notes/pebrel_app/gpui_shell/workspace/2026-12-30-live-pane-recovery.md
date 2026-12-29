# GPUI 存活窗格的恢复身份

## Status

工作区已实现，待与 Session Host 联调。

## Context

UI 崩溃后，Session Host 可能仍持有本地 PTY。冷启动会重新分配窗格编号。
如果在第一次自动保存前再次崩溃，磁盘上的编号和命令仍属于上一批 PTY。

## Evidence

[启动计数](../../../../../pebrel_app/src/session.rs)在恢复前写回旧快照。
例如旧快照中编号 1 对应任务 A，冷启动后编号 1 已分配给任务 B。
只核对编号会把 A 的标题和启动参数交给 B。对其余失配项做冷恢复还可能再次执行 B。

## Decision

[自动快照](../../../../../pebrel_app/src/gpui_shell/workspace/session_recovery.rs)在 v4 本地叶上成对保存可选的
`pane_id` 和 `pty_identity`。后者由 Host 为每个 PTY 生成，附着时保持不变。UI 只做精确比较。

[自动恢复](../../../../../pebrel_app/src/gpui_shell/workspace/live_recovery.rs)在普通实例发现存活 PTY 时，
先核对全部窗口的编号与非空身份，每个 PTY 只认领一次。保留匹配的分屏、SSH 和串口，
移除失配或重复的本地叶，折叠空分支并修正焦点。剩余 PTY 在最后一个窗口各开一个独立标签。
即使旧快照触发崩溃隔离，存活 PTY 也可独立恢复。

[附着入口](../../../../../pebrel_app/src/gpui_shell/terminal/view/startup.rs)在调用 spawn 前再次检查
存活状态和身份，失配时终止。保留视图所需的启动上下文，清掉传给 spawn 的程序及参数。
附着不发送欢迎命令或 Agent 接续输入。

## Rejected alternatives

目录、标题和遍历顺序无法区分同目录的多个任务。提前重写整个快照仍有创建 PTY 到写盘之间的崩溃窗口。
逐窗补齐会话会抢占后续窗口的匹配项。

## Consequences

有存活 PTY 时，旧格式、未托管和已退出的本地叶都无法证明归属，自动恢复会跳过它们。
独立标签从空元数据开始。复制标签、导出工作区和命名布局不携带托管身份。
普通冷启动继续使用原来的窗口编号分区和冷恢复规则。
Host 需要在创建返回前同步提供身份，并在附着完成前保持编号和身份的绑定。

## Validation

[恢复测试](../../../../../pebrel_app/src/gpui_shell/workspace/live_recovery.rs)覆盖连续崩溃、旧格式、同号异身份、
跨窗重复引用、混合分屏、SSH、串口和编号边界。
[启动测试](../../../../../pebrel_app/src/gpui_shell/terminal/view/startup.rs)检查附着前身份变化、命令参数和欢迎输入。
[快照测试](../../../../../pebrel_app/src/gpui_shell/session_restore.rs)检查分屏叶身份与目录的对应关系。

## Supersedes

None

## Revisit when

Host 允许在检查与附着之间回收同一编号时，应由 Host 原子核对身份并附着。

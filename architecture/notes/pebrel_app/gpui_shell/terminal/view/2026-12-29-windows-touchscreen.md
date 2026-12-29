# Windows 终端触摸与左键事件的归属

## Status

Implemented for #829.

## Context

Windows 把主触点提升为左键事件。终端原先按下就聚焦并启动选区、原生 Shell 编辑或
TUI 按钮上报。等到移动才判断滚动时，应用已经收到了按键，窗口也可能已经唤起输入法。

## Evidence

锁定的 GPUI 修订 8088bac9 在 gpui_windows/src/events.rs 的
`handle_mouse_down_msg` 中同步调用输入回调。GPUI 的 `track_focus` 还在冒泡阶段处理默认焦点。
Windows [GetCurrentInputMessageSource](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-getcurrentinputmessagesource)
查询当前消息，延迟任务无法恢复按下时的设备身份。

## Decision

[触摸适配器](../../../../../../pebrel_app/src/gpui_shell/terminal/view/touch.rs)
通过[平台适配器](../../../../../../pebrel_app/src/platform/pointer.rs)在左键按下时读取来源。来源缺失或报告为鼠标时再检查提升消息签名及触摸位，排除笔。
终端正文暂缓焦点和按下动作，保留浮层与滚动条命中优先级。每个视图拥有一个触点和长按任务。
轻点在原坐标成对提交按下和松开。静止 500 毫秒进入本地选词，随后沿用拖选。
垂直移动达到 8 个逻辑像素后，按原落点和逐次位移走终端滚动分发，独立累计不足一行的像素。
跨界松开、失去按键、窗口停用、视图隐藏、布局变化和会话退出都会撤销待处理动作。

## Rejected alternatives

把所有左键拖动解释为滚动会破坏鼠标选区和 TUI 拖拽。先发送左键再补释放仍可能触发点击。
直接移动历史网格会绕过 TUI 鼠标协议和备用屏滚动。

## Consequences

无需改动 GPUI 或建立全局钩子。只传普通鼠标消息的远程客户端丢失设备身份，
须由用户在命令面板为当前窗格单独开启拖动滚动。该选项在三端共用同一入口，
不跨窗格、不持久化，不改动带修饰键的鼠标操作。切换时取消未完成的手势。
它不会改变原生触屏来源的识别或修改移动端协议。

## Validation

[状态测试](../../../../../../pebrel_app/src/gpui_shell/terminal/view/touch/gesture.rs)
覆盖阈值和方向反转，设备签名单独在平台层测试。
[GPUI 测试](../../../../../../pebrel_app/src/gpui_shell/terminal/view/pointer/tests/touchscreen.rs)
只注入设备身份，检查真实控件分发、焦点、选区和 PTY 字节。原生验收需在 Windows 触摸屏上
确认滑动时软键盘保持关闭，并用笔、鼠标和触控板分别核对原有交互。

## Supersedes

None.

## Revisit when

GPUI 直接提供带设备身份、触点编号和取消事件的原生触摸流时，改用该事件流。

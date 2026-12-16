# 原生窗口隐藏与终端输出活动

## Status

Accepted

## Context

工作区绘制时按活动标签、缩放、分屏和设置页确定各窗格是否需要刷新。
窗口隐藏与切换标签不同：原生窗口系统可以立即停止派发绘制帧。

## Evidence

驻留关闭先隐藏窗口再拦截关闭。若只记录隐藏标志，下一次绘制前，
两个原本可见的分屏收到 MouseCursorDirty 仍分别发出一次刷新通知。
Windows 快速终端还会独立移动和隐藏 HWND，不经过普通窗口驻留逻辑。

## Decision

普通窗口与 Unix 快速终端在确定隐藏时立即调用
[`sync_terminal_activity`](../../../../../pebrel_app/src/gpui_shell/workspace/terminal_activity.rs)。
恢复通知可能同时指定标签和窗格，恢复时由绘制路径按最终选择更新活动状态。

Windows 快速终端沿用[动画状态](../../../../../pebrel_app/src/gpui_shell/workspace/windowing/quick_window.rs)。
向上退场期间仍允许刷新；退场结束藏窗后、从完全隐藏状态展开时，
按运行时窗口 ID 找到对应工作区并更新输出活动。后续绘制读取同一状态。

## Rejected alternatives

- 隐藏后请求额外绘制：平台不一定送帧。
- 退场开始即停更：窗口仍可见，热键还允许中途反向展开。
- 把 Windows 快速终端标作托盘驻留：会改变设置热应用和窗口召回策略。

## Consequences

隐藏立即结束输出尾帧和光标闪烁；已启用的延迟历史压缩从此时计时。
PTY 及命令继续运行。未引入新的定时器或独立的可见性缓存。

## Validation

`rendered_tabs_splits_zoom_and_settings_restore_only_presented_panes` 在隐藏和下一次绘制
之间注入光标事件，覆盖恢复到原分屏和另一标签。
`quick_output_stays_live_until_exit_finishes` 覆盖退场、反向切换、完全隐藏和展开。

## Supersedes

None

## Revisit when

平台统一提供原生可见性事件，或快速终端不再拥有独立的显隐动画时。

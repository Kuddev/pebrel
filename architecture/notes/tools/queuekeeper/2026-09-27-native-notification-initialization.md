# Windows 首次通知的 WinRT 初始化返回码

## Status

Implemented; review pending.

## Context

原生联调中首次通知返回错误，后续通知成功。Wails 2.16.0 初始化通知时先注册 COM class factory，
因此 QueueKeeper 的通知线程须先初始化 COM。go-toast 2.0.3 又在首次推送中初始化 WinRT。

## Evidence

- 本机以 `CoInitializeEx(MULTITHREADED)` 后调用相同 go-toast `Notification.Push()`，
  首次得到 `RoInitialize` 错误，HRESULT 为 `0x00000001`（S_FALSE）。
- go-ole 1.3.0 `winrt.go` 将任何非零 HRESULT 返回为错误。
- go-toast 2.0.3 `wintoast/bind_windows.go:initialize` 在该错误前已设置 initialized，
  随即返回；尚未创建 XML、ToastNotifier 或调用 Show，因此首个调用没有投递通知。
- [微软 RoInitialize 文档](https://learn.microsoft.com/windows/win32/api/roapi/nf-roapi-roinitialize)
  将 S_FALSE 定义为线程已经初始化；它仍须与 RoUninitialize 平衡。官方文档原文已联网核验。

## Decision

[通知适配](../../../../tools/queuekeeper/internal/notify/service_windows.go) 只识别同时满足
`RoInitialize:` 阶段和 `OleError.Code() == 1` 的首次初始化分支，继续一次实际投递。
记录该次成功 WinRT 初始化，在固定 OS 线程退出时调用 RoUninitialize，再释放先前 COM 初始化。
其他错误完整返回到 UI / 有界日志，不进行不确定的重复发送。

## Rejected alternatives

- 无条件重试所有失败：可能在通知已展示后再次推送。
- 启动时发送一条丢弃通知来“预热”：引入无业务意义副作用，而且仍没有处理引用计数。
- 删除 COM 初始化：Wails 注册 class factory 需要它。
- 复制整个依赖或修改 module cache：扩大维护面，且其他机器构建不复现本地修改。

## Consequences

兼容分支绑定已固定的 Wails / go-toast / go-ole 版本与错误阶段；依赖升级时须重新检查调用顺序。
“接口已接受”仍只代表 Windows API 返回成功，通知中心最终展示受系统设置影响。

## Validation

[针对性测试](../../../../tools/queuekeeper/internal/notify/service_windows_test.go) 覆盖普通成功、
首个 S_FALSE、真实发送错误、初始化后的发送错误和非初始化阶段 S_FALSE，防止错误重试产生重复通知。
测试已通过 race 检查。独立 Windows Wails 联调实例中，首次测试通知返回成功，
日志仅记录一次“系统通知接口已接受”；通知中心展示和真实邮件到达仍分别核验。

## Supersedes

None.

## Revisit when

go-ole 正确处理 S_FALSE、go-toast 导出线程级初始化，或 Wails 统一负责 COM/WinRT 生命周期后，移除此适配。

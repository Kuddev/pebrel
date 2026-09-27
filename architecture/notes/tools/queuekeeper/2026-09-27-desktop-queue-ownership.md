# 独立桌面排队工具的状态与生命周期归属

## Status

Implemented; review pending.

Superseded by [400 业务入场与模型验证的证据分离](2026-09-27-rule-400-admission-evidence.md) for Decision 3 only.

## Context

当前需求同时包含多 Key 网络调度、秒级保活、通知、托盘以及本地 Codex 凭据切换。
历史 Python retry 脚本管理 Codex 进程，其生命周期与 HTTP 探测不同。
将排队任务挂在 UI 定时器或原有审查子进程循环里，会使窗口隐藏、视图重建或脚本退出改变网络行为。

## Evidence

- [runner](../../../../tools/queuekeeper/internal/runner/engine.go) 持有每 Key 状态、在途任务、epoch 和限流时钟。
- [probe](../../../../tools/queuekeeper/internal/runner/probe.go) 复用 Go HTTP 连接池，并给整个响应设置预算。
- [应用测试](../../../../tools/queuekeeper/app_test.go) 从公共入口启动本机 HTTP 探测、保活、切换、撤销及停止。
- [Codex 适配](../../../../tools/queuekeeper/internal/codex/config.go) 将文件凭据和环境变量/OAuth/keyring 区分。
- 外部看板的刷新周期与累计请求数只说明前端刷新和平均发送量，不证明服务端队列规则或租约时长。

## Decision

1. 新工具位于 `tools/queuekeeper`，采用独立 Go module + Wails；不向 Rust workspace 加入运行时依赖。
   简体中文 HTML/CSS/JS 为嵌入资源，不安装 React/Vite 或启动常驻浏览器服务。
2. Go `runner` 是唯一调度与状态权威。UI 每秒查询快照，关闭窗口由托盘承接生命周期。
   排队成功后取消多余请求；epoch 排除迟到结果；保活优先于排队并受全局预算约束。
3. 以完成的有效模型响应确认可用；未核实的 HTTP 400 规则不写入成功判定。
   429 / Retry-After / 网络退避、额度与鉴权失败分别处理。
4. 系统通知和 SMTP 使用独立的有限队列，COM 与电源请求固定 OS 线程。
   根 context 取消、worker 等待及传输关闭由 App 统一持有。
5. Key 和 SMTP 凭据使用当前用户 DPAPI 加密；有界日志只存状态事件。
   Codex 切换适配仅原子更新文件 Key，备份加密并核对外部编辑；不重写连接配置。
6. 看板显示后端当前 Base URL、模型和 Codex 目录。联调隔离到专用数据目录和假凭据，
   不在交付实例中修改为测试地址，避免将 fixture 鉴权结果误认为上游结果。

## Rejected alternatives

- 扩展旧审查重试循环承担 HTTP 保活：进程与请求生命周期不匹配，也会破坏原工具入口。
- UI `setInterval` 发起网络请求：隐藏窗口节流和视图生命周期会影响秒级调度。
- 任意 400 直接标记成功：参数错误和权限错误都可能返回 400，缺少实际可用性证据。
- 保存明文 Key 配置或重写整份 Codex TOML：增加凭据暴露面，并影响与本功能无关的设置。
- 内嵌一个通用任务平台、消息中间件或数据库：当前单机需求由有限队列和单状态机覆盖。

## Consequences

Windows 是当前交付平台；Wails 负责窗口与原生通知，systray 负责托盘，go-toml 仅用于配置识别。
每个服务的有限队列、取消和错误反馈需持续保留。模型探测会产生实际 API 请求和用量。
可用性标记代表最近的成功响应，不是对上游分配期限的承诺；进程重启后重新探测。

## Validation

`go test -race ./...`、`go vet ./...`、`node --check frontend/app.js` 已在 Windows 本机通过。
HTTP、TLS SMTP、凭据切换均使用独立本机 fixtures；不以这些结果代替真实上游或 24 小时实测。
生产打包从实际 exe 元数据收集链接依赖的版权声明。

## Supersedes

None.

## Revisit when

上游提供明确队列/租约 API、Codex 改变凭据存储协议、需要非 Windows 平台或现有依赖修正原生生命周期时。

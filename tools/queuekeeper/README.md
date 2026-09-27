# QueueKeeper

Windows 桌面版 Codex 排队与保活工具。Go 管理网络与调度，Wails / WebView2 承载界面；
运行时不需要 Python、Node.js 或浏览器开发服务器，与 Pebrel 主程序独立启动。

## 使用

1. 双击 `QueueKeeper.exe`。首次启动读取本地 Codex 的文件凭据，地址匹配时导入当前 Key。
2. 看板上核对 **请求地址、请求模型、Codex 目录**。本机 HTTP 地址会标为“本机联调”。
3. 点击“添加 Key”录入其他 Key，或在“本地 Codex”中导入当前 Key。完整 Key 只在输入时出现。
4. 点击单个渠道“开始”或“开始全部”。出现“保活中”后会触发已启用的系统通知与邮件。
5. 点击已保活渠道的“切换使用”，将它写入本地 Codex；“当前配置”标记随写入结果更新。
6. 点击“挂到后台”或关闭主窗口，程序继续留在托盘。托盘提供打开、停止全部、退出操作。

程序默认不自动发起网络请求。在“连接与调度”勾选“下次打开程序时，自动开始全部 Key”
后，下次启动会自动运行；该选项不注册 Windows 开机启动项。

## 默认连接与调度

| 设置 | 默认值 |
| --- | --- |
| Base URL | `https://anyrouter.top/v1` |
| 请求协议 | `POST /v1/responses`，流式 Responses |
| 模型 | `gpt-6-astra`，可编辑 |
| 入场判定 | **400 规则**，同时接受有效模型响应；可切换为 200 模型验证 |
| 每 Key 排队请求上限 | 20 req/s |
| 全部 Key 请求上限 | 60 req/s |
| 每 Key 排队并发 | 2 |
| 全部在途请求上限 | 12 |
| 保活间隔 | **2 秒**，可设置为 0.2–300 秒 |
| 单请求总超时 | 20 秒 |
| 最大输出预算 | 256 tokens |
| 运行时限 | 0，即持续运行；填 24 即 24 小时后停止 |
| 渠道数量 | 最多 32 个不同 Key |

请求体使用 `stream=true`、`store=false`、`reasoning.effort=low` 和极短的文本探测。
模型应支持这些 Responses 参数。频率是发起上限，实际速率还取决于响应耗时、并发和上游限流。
保活间隔从上次响应完成后计时，不是固定起始间距；同一 Key 的保活不重叠。

默认使用标准代理环境变量；也可填写 HTTP、HTTPS 或 SOCKS5 代理 URL。
HTTPS 校验证书，HTTP 仅接受 localhost / loopback。请求不跟随重定向转发 Key。

## 状态与长期运行

```text
未启动 → 排队中 → 400 规则保活 / 模型验证保活
                  ↓
               恢复连接 → 保活 / 排队中
鉴权、额度、请求参数错误 → 已失败
手动停止 / 时限到达 → 已停止
```

- 默认 **400 规则**：收到完整且非空的 API 400 错误对象后，记为规则入场成功并进入秒级保活。
  `invalid_responses_request / invalid codex request` 属于此路径；代理 HTML、截断 JSON 和空对象不触发入场。
- 鉴权、权限、额度错误优先停止；限流与 `Retry-After` 优先等待，不因状态码为 400 而计成功。
- **200 模型验证**要求收到完成状态与有效模型文本；选择此模式后，400 仍显示请求错误并停止。
- 看板、通知与计数区分“400 规则成功”和“200 模型验证成功”。400 命中计入规则次数，不增加模型验证次数。
  当前保活标签以最近一次成功探测为准；400 保活没有模型输出，也不冒充已经完成模型验证。
- 老版加密设置缺少入场判定字段时默认启用 400 规则，原有 Key 与调度参数保持不变。
  入场规则在“连接与调度”修改；与模型、频率一样，需停止任务后保存。
- 入场后取消该 Key 的多余排队请求，再切到秒级保活；迟到响应不覆盖新状态。
- 保活优先调度。连续三次明确容量失败后重新排队，并发出状态通知。
- 429 或 `Retry-After` 触发等待；连接错误和异常响应退避重试，鉴权或额度失败停止该 Key。
- 系统通知与邮件分开排队，邮件超时不阻塞网络调度。正常保活不逐次发通知。
- 有任务时可阻止 Windows 自动休眠，同时允许屏幕熄灭；停止和退出释放该请求。
- “持续运行”指进程保持启动时持续调度。重启程序会重新确认可用性，不沿用上次的“保活中”。
- 看板每秒刷新，发送速率显示最近 60 秒窗口平均值，累计请求包括排队和保活。

保活记录当前 Key、地址和模型最近一次探测的规则结果；上游后续分配变化继续通过状态机处理。
400 规则和 200 模型验证沿用相同请求体，不根据错误状态伪造有效模型响应。

## 系统通知与邮件

“通知提醒”页可以分别测试 Windows 通知与 SMTP。系统通知通过 Windows 原生接口发送，
程序显示“接口已接受”后，可在 Windows 通知中心确认展示结果。

邮件填写 SMTP 主机、端口、登录账号、邮箱授权码、发件地址与收件地址：

- TLS / SSL 常用端口 465，STARTTLS 常用端口 587，按邮箱服务商配置填写。
- 验证服务器证书，使用 AUTH PLAIN 登录，每次投递有 15 秒总预算。
- “服务器已接受”表示 SMTP DATA 阶段返回成功；实际收件到达通过邮箱确认。
- 邮件包含渠道名称、状态和时间，不包含 Key、授权码或模型输出正文。

## 本地 Codex Key 切换

配置目录默认取 `CODEX_HOME`，未设置时取用户目录下 `.codex`；也可在界面设置。
程序读取 `config.toml` 中当前 provider / profile 与 `auth.json` 文件凭据。

- 当前文件 Key 匹配已添加渠道时，看板默认标记“当前配置”；每 3 秒重新读取本地状态。
- 最近命中入场规则且处于“400 规则保活”或“模型验证保活”的 Key 可切换，排队连接地址须与当前 provider 地址匹配。
  400 规则渠道的切换提示保留“本次未取得模型输出”，文件切换不会把规则结果改成模型验证成功。
- 仅修改 `auth.json` 的 `OPENAI_API_KEY`，保留其他 JSON 字段；`config.toml` 保持原字节不变。
- 切换前保留上一份 DPAPI 加密备份，原子写入后重新读取核验。提供“撤销上次切换”。
- 检测到配置被其他程序改动时停止覆盖；撤销时也核对当前凭据仍是上次切换写入的版本。
- 切换不停止任何渠道的排队或保活。已运行 Codex 会话请新开或重启，让它重新加载凭据。
- 环境变量 Key、内联 Token、系统 keyring、OAuth 登录只显示识别结果，不覆盖这些登录方式。
  命令行及项目级配置覆盖由 Codex 自身处理。

## 存储与隔离运行

默认数据目录：`%APPDATA%\QueueKeeper`。

- `settings.dpapi`：Key、SMTP 授权码和设置，使用当前 Windows 用户 DPAPI 加密。
- 日志为 UTF-8 JSONL，仅记录状态变化，最多两份约 1 MiB 文件；看板保留有限的近期事件。
- WebView2 用户数据位于该目录的 `webview` 子目录。
- DPAPI 数据绑定 Windows 用户；更换可执行文件位置不改变数据目录。

指定独立目录时使用完整路径：

```powershell
.\QueueKeeper.exe --data-dir "D:/QueueKeeper-data" --codex-home "C:/Users/USER/.codex"
```

自动化联调应使用独立数据目录、独立 Codex 目录、假 Key 和本机 API；不要在用户正在操作的实例中运行 UI 自动化。
本程序不会上传 Key 到排队看板站点，Key 仅用于配置的 API 请求地址。

## 从源码构建

环境：Windows x64、Go 1.27.1（支持自动工具链下载）、Microsoft Edge WebView2 Runtime。
WebView2 使用系统安装的 Runtime；构建时缺少它会得到明确启动提示。

在仓库根目录运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\queuekeeper\build.ps1
```

产物：`dist\queuekeeper\QueueKeeper.exe`、README、根 LICENSE、实际链接依赖的版权声明和 SHA256。
脚本每次执行生产构建，不把 Wails dev 输出当交付文件。`-OutputDirectory` 可指定其他输出目录。

针对性检查：

```powershell
cd tools\queuekeeper
go test -race ./...
go vet ./...
node --check frontend/app.js
```

测试覆盖本机 HTTP 入场/保活/重排、取消与限速、流式响应解析、Codex Key 切换/撤销及秘密保留、
本机 TLS / STARTTLS SMTP 和首次通知初始化分支。实际上游账号、真实邮箱到达和 24 小时连续运行需分别实测。

## 代码职责

- `internal/runner`：唯一排队/保活状态机、HTTP 传输、响应判定与限速。
- `internal/codex`：只负责本地文件凭据识别、切换与还原。
- `internal/storage`：DPAPI、原子写入、有限事件日志。
- `internal/notify`：Windows 通知和 SMTP 独立投递。
- `internal/platform`：Windows 电源请求生命周期。
- `app.go` / `native_windows.go`：应用编排、Wails bridge、托盘和退出。
- `frontend`：静态简体中文界面，只呈现已脱敏状态，不调度上游请求。

源代码采用仓库根目录 GPL-3.0 许可证；构建包保留第三方许可证。

# Codex 只读审查的 high-demand 重试器

`codex_retry.py` 用主机上已安装的 Codex CLI 对一个 Git 仓库跑一次只读代码审查，
在明确的容量、瞬时 HTTP 或断流错误后按 1,2,3,4,5 秒循环退避重试，
已有实际进展的渠道续接原会话，拿到第一份完整报告即停止。仅依赖 Python 3.11+
标准库；默认只预览，加 `--apply` 才会联网。脚本不修改 Codex 配置和凭据，
模型保持只读权限，运行记录写入仓库的 `tmp/codex-retry/`。

支持两条无需自建服务器的路径：本机自主重试并发送通知，或先监听成功邮件，
再接手同一套审查。通知可直连邮箱 SMTP 或托管 Webhook；未配置时只写本地通知记录。

`codex_retry_gui.py`（`start-codex-retry.cmd` 启动）是同一个运行器的 Tkinter
监视窗口：填仓库目录、可选渠道文件、间隔和最大次数，显示状态与最终回答，
「停止」通过日志目录里的 `stop.request` 文件通知运行器，不会杀掉半个进程树。
审查成功时：命令行打印 `Review complete.` 加响铃并退出码 0；窗口响铃、置前、
状态栏变成「审查完成，已停止重试」并弹出「现在打开报告吗」，「打开报告」按钮启用。
其他结束状态只改状态栏与日志，不弹窗。

在仓库根目录运行（Windows 用 `python`，其他平台用 `python3`）：

```sh
# 预览：打印解析出的 Codex 命令、provider 和退避序列，不发请求。
python scripts/codex_retry.py

# 单渠道：使用 ~/.codex/config.toml 里的 model_provider 与登录凭据。
python scripts/codex_retry.py --apply

# 多渠道：每个渠道各自退避，一个渠道 high demand 时立刻换下一个。
python scripts/codex_retry.py --apply --channels tmp/codex-retry/channels.toml

# 自定义退避序列与总尝试上限（0 = 不限）；每次尝试超过 --attempt-timeout 秒即停止、不重放。
python scripts/codex_retry.py --apply --intervals 5,10,30 --max-attempts 20 --attempt-timeout 1800

# 更短的失败后间隔；这是退避时间，不是上游请求频率保证。
python scripts/codex_retry.py --apply --channels tmp/codex-retry/channels.toml --intervals 0.25,0.5,1,2,5
```

`--codex` 可指定 Codex 可执行文件；Windows 上的 npm shim（`codex.cmd`）会被换成
`node …/@openai/codex/bin/codex.js` 直接执行，避免 cmd.exe 的引号问题。
`--repo` 默认是脚本所在仓库，必须是现有的 Git 工作树。

## 通知与邮件接手（本机运行）

配置样本为 [`codex-retry-automation.example.toml`](codex-retry-automation.example.toml)。
复制到 `tmp/codex-retry/automation.toml`，填入邮箱服务商的 SMTP/IMAP 主机、邮箱地址，
以及与 `channels.toml` 对应的渠道名。密码使用邮箱应用密码或授权码，通过环境变量读取，
不写进 TOML；若只用托管机器人，删除 SMTP 配置并启用样本中的 Webhook 表。

```powershell
Copy-Item scripts/codex-retry-automation.example.toml tmp/codex-retry/automation.toml
# 编辑 automation.toml，替换主机、发件人、收件人和邮件匹配条件。
$env:CODEX_RETRY_MAIL_USER = 'you@example.com'
$env:CODEX_RETRY_MAIL_PASSWORD = [System.Net.NetworkCredential]::new('', (Read-Host '邮箱应用密码/授权码' -AsSecureString)).Password

# 先预览，不连接模型、邮箱或 Webhook。
python -u scripts/codex_retry.py --channels tmp/codex-retry/channels.toml --automation tmp/codex-retry/automation.toml

# 路径一：直接重试，出现实际进展及最终结果时通知；Windows 运行期间阻止空闲睡眠。
python -u scripts/codex_retry.py --apply --channels tmp/codex-retry/channels.toml --automation tmp/codex-retry/automation.toml --keep-awake

# 路径二：先收邮件信号，再优先用邮件对应的渠道开始任务。
python -u scripts/codex_retry.py --apply --channels tmp/codex-retry/channels.toml --automation tmp/codex-retry/automation.toml --wait-mail --keep-awake
```

- `--automation` 可省略，此时从 `--channels` 文件中读取 `[notifications]` 和 `[mailbox]`。
  因而现有命令和 GUI 的渠道文件入口也能启用发通知；收信接手使用 CLI 的 `--wait-mail`。
- 默认通知 `active`、`completed`、`stopped` 三种事件，同一运行每种事件只排队一次。
  `active` 来自实际工具/模型工作事件，不把 `turn.started`、HTTP 连接建立或本地心跳
  当成已经获得可用响应。`completed` 仍要求原有完整报告判据。
- 通知只含运行标识、尝试次数、渠道和状态，不含报告正文、邮件正文、提示词、密钥或
  本机绝对路径。通知和收信专用环境变量从 Codex 子进程的继承环境中移除。
- SMTP 支持 TLS 直连（通常 465）或 STARTTLS（通常 587）。Webhook 支持 `generic`、
  `feishu`、`dingtalk`、`wecom` 文本格式；有签名/关键词要求时，接收方需配置相应规则。
  默认不跟随重定向，HTTPS 接收地址从 `url_env` 指定的环境变量读取。
- 投递由本次运行拥有的独立线程处理，完成报告先落盘，退出前收尾通知。每个事件、
  每种通知通道最多尝试 3 次；只重试网络、HTTP 429/5xx、SMTP 4xx，间隔为 1、2 秒。
  `timeout` 是网络操作超时（默认 8 秒），不是整轮任务时限。通知失败不会重跑审查。
  `accepted` 表示 SMTP/Webhook 接收方已接受，不等于邮箱已送达或用户已阅读。
- 邮件监听使用 TLS IMAP 和只读 `BODY.PEEK`，不把邮件标成已读。先看到
  `Mailbox listener ready`，再提交上游排队任务；只有建立监听基线后新增的邮件才会触发。
  发件人、主题关键词以及可选正文标识必须同时匹配，请使用能区分具体 Key/渠道的标识。
  正文匹配读取前 64 KiB；相关邮件超限且尚未匹配到标识时会明确停止，不静默跳过信号。
  长邮件可用唯一主题标识、移除 `body_contains`，让触发条件只依赖邮件头。
- 每 15 秒检查新邮件（可配 5–300 秒），断线重连保留 UID 水位；不会因重新登录漏过
  断线期间到达的邮件。邮箱 UIDVALIDITY 改变时停止并要求重新建立基线，不猜测邮件身份。
  默认最多等 24 小时；超时/取消均不会提交模型任务。邮件只作为启动信号，正文不进入提示词。
- `--keep-awake` 仅作用于 Windows 的空闲睡眠，结束或异常退出时恢复当前线程的电源请求。
  不改变电源计划、不强制亮屏，也不阻止用户手动睡眠。无人值守运行仍以本机开机联网为前提。

## 渠道文件

多 key 保活类似 CLIProxyAPI 的多凭据轮询：渠道按「最久未用」轮转，失败的渠道
单独进入退避，其余渠道继续；全部渠道都在退避时才等待最早恢复的那个。
文件是 TOML，建议放在 `tmp/codex-retry/`（`tmp/` 已被 gitignore），
其中含 key，绝不能提交：

```toml
[[channels]]
name = "anyrouter-a"            # 日志与 status.json 里的渠道名，可省略
provider = "hlool_api_codex"    # ~/.codex/config.toml 里 [model_providers.*] 的表名，可省略
model = "gpt-6-astra"           # 可省略；等价于 codex -m
api_key = "sk-..."              # 与 api_key_env 二选一

[[channels]]
name = "anyrouter-b"
api_key_env = "ANYROUTER_KEY_B" # 启动时从环境变量读取

[[channels]]
name = "second-account"
codex_home = "C:/Users/me/.codex-second"   # 另一套 config.toml + auth.json（另一个登录账号）
```

key 只通过环境变量 `CODEX_RETRY_API_KEY` 传给该次 Codex 进程，并用 `-c`
把该 provider 的 `env_key` 指到它、`requires_openai_auth=false`，命令行与日志里
不出现 key。`codex_home` 渠道用自己的 `CODEX_HOME`，provider 取那套配置的默认值。

## 重试规则

- 只认 `turn.failed` / `error` 事件里的文案，工具输出和模型回答里出现同样句子不算。
  视为瞬时并重试的有：Codex 把 HTTP 500 固定映射成的 "We're currently experiencing
  high demand…"、503 `server_is_overloaded` 映射成的 "Selected model is at capacity…"
  （`codex-rs/codex-api/src/api_bridge.rs`）、其他 5xx 与普通 429 的
  "unexpected status 5xx …" / "exceeded retry limit, last status: …"、以及
  "Connection failed:" / "Error while reading the server response"（`protocol/src/error.rs`）。
  当前 CLI 的 "stream disconnected before completion" 也按断流处理。
  实测 anyrouter 在长时间 500 之后会夹一个 `502 Bad Gateway`，同样按瞬时处理。
- 400/401/403、"Quota exceeded"、"usage limit" 等终态错误：该渠道被禁用，其他渠道继续；
  即使同时带有 429/5xx，也优先识别明确的 `insufficient_quota`、鉴权或额度耗尽文案。
  全部禁用即停止，`status.json` 记录最后一种结果。非 JSON 的事件行一律按 `incomplete` 停止。
- 每次尝试默认带 `RUST_LOG=codex_otel=info`（已设置则沿用，约 5 KB/次），于是 `attempt-NNNNN.stderr.log`
  里有 Codex 自己的遥测行 `event.name="codex.api_request" http.response.status_code=500
  attempt=0 …`：这是判断依据的独立佐证——状态码来自上游，句子由 Codex 生成，脚本只做匹配。
- 每个渠道独立按 `--intervals` 循环：第 n 次失败等第 n 个值，走完一轮回到开头。
  每个间隔至少 0.1 秒，默认仍是 1–5 秒；总耗时还包括请求、CLI 启动和收尾。
- 获得实际进展后记录该渠道的 `thread_id`；下一次瞬时失败重试使用
  `codex exec … resume <明确的 UUID>` 继续原审查。会话不跨渠道迁移，不使用 `--last`。
  新会话尚未有进展时仍轮换渠道；`--fresh-attempts` 恢复每次从头开始的行为。
  这些恢复记录属于当前运行；重新启动脚本不会自动接管上次的运行目录。
- 成功判据是 `turn.completed`、退出码 0 且 `--output-last-message` 文件非空。
- 每次尝试都会用 `-c model_providers.<名字>.request_max_retries=0` 和
  `stream_max_retries=0` 关闭 Codex 自带的重试（当前官方默认 4 次请求重试、5 次流重试），
  否则 500 会先在 Codex 内部退避几十秒才冒出来。Codex 按 `.` 硬拆 `-c` 的键名，
  不处理引号，所以只有由字母、数字、`_`、`-` 组成的 provider 名能被覆盖；
  名字含点时脚本跳过覆盖并在预览里提示。

配置依据：[OpenAI Docs 配置参考](https://developers.openai.com/codex/config-reference/)
及[非交互会话恢复](https://developers.openai.com/codex/noninteractive/)，本机验证版本为
`codex-cli 0.157.0`。

## 日志

每次运行在 `<repo>/tmp/codex-retry/<时间>-<随机>/` 下写：
`attempt-NNNNN.jsonl`（Codex 事件流）、`attempt-NNNNN.stderr.log`、
`attempt-NNNNN.md`（该次的最终回答）、`review.md`（成功后的报告副本）、
`status.json`（`state`、`attempt`、`channel`、`next_delay_seconds`、各渠道的
失败数与剩余等待）。同一仓库同时只允许一个运行器（`runner.lock` 文件锁）。
在日志目录里创建 `stop.request` 可随时停止；等待期间每 0.1 秒检查一次。

运行期间每 15 秒更新本地心跳，含当前线程 ID、是否已有进展、尝试耗时和距上次事件的
秒数。心跳不发送模型请求，也不伪造上游响应。邮件阶段使用 `mail_wait` / `mail_ready`，
并记录 UID 水位但不保存邮件内容。`notifications.jsonl` 独立记录通知的
`local` / `queued` / `retrying` / `accepted` / `failed`，不覆盖审查状态；它是投递日志，
不是跨重启自动重发队列。

## 边界

- 串行请求：任一时刻只有一个 Codex 进程，多渠道是交替而不是并发。
- 保活在这里指真实任务持续执行、短暂断流续跑、本地心跳和可选防空闲睡眠；
  不发送额外的空模型请求，不把 HTTP 400 当成成功，也不声明能够预约或永久保留上游容量。
- 退避只针对服务端明确的容量错误，不保证请求最终成功；`--max-attempts`
  是所有渠道合计的次数。
- 单次尝试超时会杀掉整棵进程树并停止，不自动重放；超时不是渠道级证据。
- Codex 在 `turn.completed` 之后还会做插件同步等收尾，隔离环境里可能多等 10 秒
  左右才退出；脚本以进程退出为准。

## 验证

`python -m unittest scripts.tests.test_codex_retry` 用替身 Codex 覆盖事件判定、
渠道文件、退避交错、续跑、通知隔离、邮件水位/重连、取消/超时/锁与 `main()` 全链路。
Webhook 使用本机 HTTP 接收端验证，SMTP/IMAP 使用协议替身；真实邮箱和机器人需填入
自己的配置后验收。设置 `CODEX_RETRY_LIVE=1`
再运行会额外驱动本机真实 Codex 访问一个本地假 Responses 端点（先回 500 再成功），
验证 `-c` 覆盖确实让每次尝试只发一个 HTTP 请求、真实 `turn.failed` 文案被判为
high demand、渠道 key 落到 `Authorization` 头，以及部分响应断流后确实续接同一个会话。

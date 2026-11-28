# 鼠标只提交有界的定位请求；文本、原生选区和撤销仍归 PSReadLine。
# F13..F24 的私有组合键传整数，不走会逐位重绘的 DigitArgument。
function global:Write-PebrelEditReply {
    param([string]$Value)
    $encoded = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($Value))
    [Console]::Write("$([char]27)]1337;SetUserVar=pebrel_input_edit=$encoded$([char]7)")
}

function global:Start-PebrelInputEdit {
    $global:PebrelEditSnapshot = $null
    $global:PebrelEditApplied = 0
    $global:PebrelEditNumber = -1
    $global:PebrelEditActive = $false
    # 未知 ReadLine wrapper 可能运行其他编辑器，不能给它发送私有按键。
    $previous = [string]$global:NebulaPreviousPSConsoleHostReadLine
    $native = $global:PebrelNativeReadLine -or -not $previous -or $previous -match '(?s)^\s*(Microsoft\.PowerShell\.Core\\Set-StrictMode -Off\s*)?\[Microsoft\.PowerShell\.PSConsoleReadLine\]::ReadLine\(\$host\.Runspace,\s*\$ExecutionContext\)\s*$'
    # 用户可在会话中改键；只在新提示符复核，不把枚举搬进鼠标或绘制热路径。
    $bindings = @(Get-PSReadLineKeyHandler -Bound -ErrorAction SilentlyContinue |
        Where-Object { $_.Key -match '^(Ctrl\+Shift|Shift\+Ctrl)\+F(1[3-9]|2[0-4])$' -and $_.Function -like 'PebrelInput*' })
    if ($global:PebrelEditInstalled -and $bindings.Count -eq 12 -and $native -and
        ([Microsoft.PowerShell.PSConsoleReadLine]::GetOptions()).EditMode -ne 'Vi') {
        $global:PebrelEditActive = $true
        Write-PebrelEditReply 'ready;1'
    } else {
        Write-PebrelEditReply 'ready;0'
    }
}

$global:PebrelInputAction = [Action[Nullable[ConsoleKeyInfo], object]] {
    # 此处直接作为 ReadLine Action 执行，避免每个请求再经过两层函数管线。
    $reply = $null
    $request = 0
    try {
        $number = $global:PebrelEditNumber
        $global:PebrelEditNumber = -1
        if (-not $global:PebrelEditActive -or $number -lt 0) { return }
        $operation = $number % 10
        $value = [int][math]::Floor($number / 10)
        if ($operation -eq 4) {
            $global:PebrelEditSnapshot = $null
            $reply = if ($global:PebrelEditApplied -eq $value) { "applied;$value" } else { "reject;$value" }
        } elseif ($operation -eq 1) {
            $global:PebrelEditSnapshot = $null
            $line = ''; $cursor = 0
            [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)
            # 一次手势最多传 4 KiB 原文；超过预算只保留终端复制选择。
            if ([Text.Encoding]::UTF8.GetByteCount($line) -gt 4096 -or $line.Contains("`t")) {
                $reply = "reject;$value"
            } else {
                # GetOptions 返回编辑器现有对象，避免每次手势启动 cmdlet 输出管线。
                $options = [Microsoft.PowerShell.PSConsoleReadLine]::GetOptions()
                $continuation = [regex]::Replace([string]$options.ContinuationPrompt, "\x1b\[[0-9;]*m", '')
                if ($continuation.Length -gt 64 -or $continuation -match '[\x00-\x1f]') {
                    $reply = "reject;$value"
                } else {
                    $global:PebrelEditSnapshot = @($line, $cursor, $value, -1, [Environment]::TickCount)
                    $reply = "snapshot;$value;$cursor;" + $continuation + "`n" + $line
                }
            }
        } else {
            $snapshot = $global:PebrelEditSnapshot
            if (-not $snapshot) { return }
            if ($operation -eq 2) {
                $snapshot[3] = $value
                return
            }
            if ($operation -ne 3) { return }
            $global:PebrelEditSnapshot = $null
            $request = $snapshot[2]
            $anchor = [int]$snapshot[3]
            $line = ''; $cursor = 0
            [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)
            # 屏幕核对之后再校验编辑器真值，避免延迟回复或外部输入改错命令。
            $age = [long][Environment]::TickCount - [long]$snapshot[4]
            if ($age -lt 0 -or $age -gt 1500 -or $line -cne $snapshot[0] -or
                $cursor -ne $snapshot[1] -or $anchor -lt 0 -or
                $anchor -gt $line.Length -or $value -gt $line.Length) {
                $reply = "reject;$request"
            } else {
                if ($anchor -ne $cursor) {
                    [Microsoft.PowerShell.PSConsoleReadLine]::SetCursorPosition($anchor)
                }
                if ($value -gt $anchor) {
                    [Microsoft.PowerShell.PSConsoleReadLine]::SelectForwardChar($null, [int]($value - $anchor))
                } elseif ($value -lt $anchor) {
                    [Microsoft.PowerShell.PSConsoleReadLine]::SelectBackwardChar($null, [int]($anchor - $value))
                }
                $global:PebrelEditApplied = $request
                $reply = "applied;$request"
            }
        }
    } catch {
        if (-not $request -and $global:PebrelEditSnapshot) { $request = $global:PebrelEditSnapshot[2] }
        $global:PebrelEditSnapshot = $null
        $global:PebrelEditNumber = -1
        if ($request) { $reply = "reject;$request" }
    }
    if ($null -ne $reply) {
        $encoded = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($reply))
        [Console]::Write("$([char]27)]1337;SetUserVar=pebrel_input_edit=$encoded$([char]7)")
    }
}

$global:PebrelEditInstalled = $false
& {
if (Get-Command Set-PSReadLineKeyHandler -ErrorAction SilentlyContinue) {
    try {
        $keys = @(13..24 | ForEach-Object { "Ctrl+Shift+F$_" })
        # 不覆盖用户宏键；重复 source 只接受本集成自己的 handler。
        $occupied = @(Get-PSReadLineKeyHandler -Bound -ErrorAction Stop |
            Where-Object { $_.Key -match '^(Ctrl\+Shift|Shift\+Ctrl)\+F(1[3-9]|2[0-4])$' -and $_.Function -notlike 'PebrelInput*' })
        if ($occupied.Count -eq 0) {
            # ScriptBlock 重载会暂时恢复 shell 的 ConsoleMode。原生 Action 重载
            # 保持 ReadLine 模式，不让私有协议按键进入临时的外部程序模式。
            $begin = [Action[Nullable[ConsoleKeyInfo], object]] {
                $global:PebrelEditNumber = 0
            }
            [Microsoft.PowerShell.PSConsoleReadLine]::SetKeyHandler(@($keys[0]), $begin, 'PebrelInputBegin', '')
            $digitAction = [Action[Nullable[ConsoleKeyInfo], object]] {
                param($key, $arg)
                $digit = [int]$key.Key - [int][ConsoleKey]::F14
                if ($global:PebrelEditNumber -ge 0 -and $global:PebrelEditNumber -le 999999) {
                    $global:PebrelEditNumber = $global:PebrelEditNumber * 10 + $digit
                } else {
                    $global:PebrelEditNumber = -1
                }
            }
            [Microsoft.PowerShell.PSConsoleReadLine]::SetKeyHandler([string[]]$keys[1..10], $digitAction, 'PebrelInputDigit', '')
            [Microsoft.PowerShell.PSConsoleReadLine]::SetKeyHandler(@($keys[11]), $global:PebrelInputAction, 'PebrelInputApply', '')
            $global:PebrelEditInstalled = $true
        }
    } catch {}
}
}

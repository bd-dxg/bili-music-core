param(
    [int]$DurationMinutes = 60,
    [int]$IntervalSeconds = 60,
    [string]$OutCsv = "",
    [string]$ProfileRoot = "",
    [string]$ExePath = "",
    [switch]$KeepRunning,
    [switch]$KeepProfile
)

$ErrorActionPreference = 'Stop'
if ($DurationMinutes -lt 1) { throw "DurationMinutes 必须 >= 1" }
if ($IntervalSeconds -lt 1) { throw "IntervalSeconds 必须 >= 1" }

$repo = Split-Path -Parent $PSScriptRoot
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
if (-not (Get-Command cua-driver -ErrorAction SilentlyContinue)) { throw "缺少 cua-driver CLI（需用于静音与开始播放自动化）" }
if (-not $ExePath) { $ExePath = Join-Path $repo "target\release\bili-music-core.exe" }
$ExePath = [IO.Path]::GetFullPath($ExePath)
if (-not (Test-Path $ExePath)) { throw "找不到可执行文件: $ExePath" }
if (-not $OutCsv) { $OutCsv = Join-Path $env:TEMP "bili-soak-$stamp.csv" }
$OutCsv = [IO.Path]::GetFullPath($OutCsv)
$OutDir = Split-Path -Parent $OutCsv
if ($OutDir -and -not (Test-Path $OutDir)) { New-Item -ItemType Directory -Path $OutDir -Force | Out-Null }
if (-not $ProfileRoot) { $ProfileRoot = Join-Path $env:TEMP "bili-soak-profile-$stamp" }
$ProfileRoot = [IO.Path]::GetFullPath($ProfileRoot)

$dest = Join-Path $ProfileRoot "bili-music-core"
$src = Join-Path $env:LOCALAPPDATA "bili-music-core"
if (-not (Test-Path $dest)) {
    if (-not (Test-Path $src)) { throw "本机缺少音乐库配置目录: $src" }
    New-Item -ItemType Directory -Path $ProfileRoot -Force | Out-Null
    Copy-Item $src $dest -Recurse -Force
}
$db = Join-Path $dest "library.db"
if (-not (Test-Path $db)) { throw "临时配置缺少 library.db: $db（请先在本地音乐库添加至少一首歌曲）" }

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class SoakProcMem {
    [StructLayout(LayoutKind.Sequential)]
    struct PROCESS_MEMORY_COUNTERS {
        public uint cb; public uint PageFaultCount;
        public UIntPtr PeakWorkingSetSize; public UIntPtr WorkingSetSize;
        public UIntPtr QuotaPeakPagedPoolUsage; public UIntPtr QuotaPagedPoolUsage;
        public UIntPtr QuotaPeakNonPagedPoolUsage; public UIntPtr QuotaNonPagedPoolUsage;
        public UIntPtr PagefileUsage; public UIntPtr PeakPagefileUsage;
        public UIntPtr PrivateUsage;
    }
    [DllImport("psapi.dll", SetLastError = true)]
    static extern bool GetProcessMemoryInfo(IntPtr hProcess, out PROCESS_MEMORY_COUNTERS counters, uint size);
    public static long[] Get(IntPtr handle) {
        PROCESS_MEMORY_COUNTERS c;
        if (!GetProcessMemoryInfo(handle, out c, (uint)Marshal.SizeOf(typeof(PROCESS_MEMORY_COUNTERS)))) throw new Exception("GetProcessMemoryInfo failed");
        return new long[] { (long)c.WorkingSetSize, (long)c.PrivateUsage, (long)c.PagefileUsage };
    }
}
'@

$session = "bili-soak"
$stdoutLog = "$OutCsv.stdout.log"
$stderrLog = "$OutCsv.stderr.log"
$shotFile = "$OutCsv.end.png"
$proc = $null
$writer = $null
$ok = $false

function Get-SoakWindow([int]$ProcessId) {
    try {
        $json = & cua-driver call list_windows 2>$null | ConvertFrom-Json
    } catch {
        return $null
    }
    return $json._legacy_windows | Where-Object {
        $_.pid -eq $ProcessId -and $_.title -eq 'bili-music-core'
    } | Select-Object -First 1
}

function Send-CuaClick([int]$ProcessId, [int]$WindowId, [int]$X, [int]$Y) {
    $payload = @{
        pid = $ProcessId
        window_id = $WindowId
        x = $X
        y = $Y
        delivery_mode = "foreground"
        session = $session
    } | ConvertTo-Json -Compress
    & cua-driver call click $payload 2>$null | Out-Null
}

function Get-TreeText([int]$ProcessId, [int]$WindowId) {
    $payload = @{ pid = $ProcessId; window_id = $WindowId; session = $session } | ConvertTo-Json -Compress
    $state = & cua-driver call get_window_state $payload 2>$null | ConvertFrom-Json
    if ($state.tree_markdown) { return [string]$state.tree_markdown }
    return ""
}

function Measure-SoakProcess([int]$ProcessId) {
    $p = Get-Process -Id $ProcessId -ErrorAction Stop
    $m = [SoakProcMem]::Get($p.Handle)
    [pscustomobject]@{
        WorkingSetMB = [Math]::Round($m[0] / 1MB, 3)
        PrivateMB = [Math]::Round($m[1] / 1MB, 3)
        CommitMB = [Math]::Round($m[2] / 1MB, 3)
        Threads = $p.Threads.Count
        Handles = $p.HandleCount
        CpuTotal = $p.TotalProcessorTime.TotalSeconds
    }
}

try {
    $proc = Start-Process -FilePath $ExePath -PassThru -WindowStyle Hidden `
        -Environment @{ LOCALAPPDATA = $ProfileRoot } `
        -RedirectStandardOutput $stdoutLog -RedirectStandardError $stderrLog
    $procId = $proc.Id
    Write-Output "soak 启动: pid=$procId profile=$ProfileRoot exe=$ExePath"

    $win = $null
    $deadline = (Get-Date).AddSeconds(30)
    while ((Get-Date) -lt $deadline) {
        $win = Get-SoakWindow $procId
        if ($win) { break }
        Start-Sleep -Milliseconds 500
    }
    if (-not $win) { throw "等待 bili-music-core 主窗口超时（pid=$procId）" }
    $winId = [int]$win.window_id
    Write-Output "窗口就绪: window_id=$winId bounds=$($win.width)x$($win.height) at $($win.x),$($win.y)"

    $stateArgs = @{ pid = $procId; window_id = $winId; session = $session } | ConvertTo-Json -Compress
    & cua-driver call get_window_state $stateArgs --screenshot-out-file "$OutCsv.start.png" 2>$null | Out-Null
    Start-Sleep -Seconds 2
    & cua-driver call get_window_state $stateArgs 2>$null | Out-Null

    # 点击音量条最左端静音（0%），避免长时间测试持续出声。
    $muteX = [int]$win.width - 134
    $muteY = [int]$win.height - 62
    Send-CuaClick $procId $winId $muteX $muteY
    Start-Sleep -Milliseconds 500
    $tree = Get-TreeText $procId $winId
    $muted = $tree -match '(?m)Text "0%"'
    Write-Output "静音点击 ($muteX,$muteY): muted=$muted"

    # 通过全局热键开始播放；热键全局注册，前台窗口不同也有效。
    & cua-driver call hotkey '{"keys":["ctrl","alt","p"],"scope":"desktop"}' 2>$null | Out-Null
    Start-Sleep -Seconds 3
    $tree = Get-TreeText $procId $winId
    if ($tree -notmatch 'Text "暂停"') {
        & cua-driver call hotkey '{"keys":["ctrl","alt","p"],"scope":"desktop"}' 2>$null | Out-Null
        Start-Sleep -Seconds 3
        $tree = Get-TreeText $procId $winId
    }
    $playing = $tree -match 'Text "暂停"'
    Write-Output "播放状态: playing=$playing"
    if (-not $playing) { throw "未能通过全局热键开始播放，终止浸泡测试" }

    $writer = [IO.StreamWriter]::new($OutCsv, $false, [Text.Encoding]::UTF8)
    $writer.WriteLine("timestamp,elapsed_sec,working_set_mb,private_mb,commit_mb,threads,handles,cpu_total_sec,cpu_pct_interval")
    $writer.Flush()

    $start = Get-Date
    $prev = Measure-SoakProcess $procId
    $prevTime = Get-Date
    $samples = [System.Collections.Generic.List[object]]::new()

    while ($true) {
        $now = Get-Date
        $elapsed = ($now - $start).TotalSeconds
        if ($elapsed -ge ($DurationMinutes * 60)) { break }
        $m = Measure-SoakProcess $procId
        $dt = ($now - $prevTime).TotalSeconds
        $cpuPct = if ($dt -gt 0) { [Math]::Round(($m.CpuTotal - $prev.CpuTotal) / $dt * 100.0, 3) } else { 0.0 }
        $row = [pscustomobject]@{
            Timestamp = $now.ToString('s')
            ElapsedSec = [Math]::Round($elapsed, 1)
            WorkingSetMB = $m.WorkingSetMB
            PrivateMB = $m.PrivateMB
            CommitMB = $m.CommitMB
            Threads = $m.Threads
            Handles = $m.Handles
            CpuTotalSec = [Math]::Round($m.CpuTotal, 3)
            CpuPct = $cpuPct
        }
        $samples.Add($row)
        $line = "{0},{1},{2},{3},{4},{5},{6},{7},{8}" -f $row.Timestamp, $row.ElapsedSec, $row.WorkingSetMB, $row.PrivateMB, $row.CommitMB, $row.Threads, $row.Handles, $row.CpuTotalSec, $row.CpuPct
        $writer.WriteLine($line)
        $writer.Flush()
        Write-Output ("[{0:hh\:mm\:ss}] WS={1}MB Private={2}MB Threads={3} CPU={4}%" -f ($now - $start), $row.WorkingSetMB, $row.PrivateMB, $row.Threads, $row.CpuPct)
        $prev = $m
        $prevTime = $now
        $remaining = ($DurationMinutes * 60) - $elapsed
        Start-Sleep -Seconds ([Math]::Max(1, [Math]::Min($IntervalSeconds, $remaining)))
    }

    # 结束采样并核对仍在播放。
    $tree = Get-TreeText $procId $winId
    $stillPlaying = $tree -match 'Text "暂停"'
    & cua-driver call get_window_state $stateArgs --screenshot-out-file $shotFile 2>$null | Out-Null
    $final = Measure-SoakProcess $procId
    $rows = $samples | Measure-Object WorkingSetMB -Minimum -Maximum -Average
    $priv = $samples | Measure-Object PrivateMB -Minimum -Maximum -Average
    $threadStats = $samples | Measure-Object Threads -Minimum -Maximum -Average
    $firstN = @($samples | Select-Object -First ([Math]::Min(5, $samples.Count)))
    $lastN = @($samples | Select-Object -Last ([Math]::Min(5, $samples.Count)))
    $firstWs = ($firstN | Measure-Object WorkingSetMB -Average).Average
    $lastWs = ($lastN | Measure-Object WorkingSetMB -Average).Average
    $firstPriv = ($firstN | Measure-Object PrivateMB -Average).Average
    $lastPriv = ($lastN | Measure-Object PrivateMB -Average).Average
    Write-Output "---- 浸泡测试汇总 ----"
    Write-Output ("时长: {0} 分钟, 采样间隔: {1} 秒, 样本数: {2}" -f $DurationMinutes, $IntervalSeconds, $samples.Count)
    Write-Output ("仍在播放: {0}, 结束 WS={1}MB Private={2}MB Threads={3}" -f $stillPlaying, $final.WorkingSetMB, $final.PrivateMB, $final.Threads)
    Write-Output ("Working Set: min={0} max={1} avg={2} 首5均值={3} 末5均值={4} 变化={5}MB" -f $rows.Minimum, $rows.Maximum, [Math]::Round($rows.Average, 2), [Math]::Round($firstWs, 2), [Math]::Round($lastWs, 2), [Math]::Round($lastWs - $firstWs, 2))
    Write-Output ("Private: min={0} max={1} avg={2} 首5均值={3} 末5均值={4} 变化={5}MB" -f $priv.Minimum, $priv.Maximum, [Math]::Round($priv.Average, 2), [Math]::Round($firstPriv, 2), [Math]::Round($lastPriv, 2), [Math]::Round($lastPriv - $firstPriv, 2))
    Write-Output ("线程: min={0} max={1} avg={2}" -f $threadStats.Minimum, $threadStats.Maximum, [Math]::Round($threadStats.Average, 1))
    Write-Output "CSV: $OutCsv"
    Write-Output "结束截图: $shotFile"
    if (Test-Path $stderrLog) {
        $err = Get-Content $stderrLog -ErrorAction SilentlyContinue | Select-Object -First 20
        if ($err) { Write-Output "stderr 前 20 行:"; $err | ForEach-Object { Write-Output $_ } }
    }
    if (-not $stillPlaying) { throw "浸泡结束时应用已不在播放状态" }
    $ok = $true
} finally {
    if ($writer) { $writer.Close() }
    if ($proc -and -not $KeepRunning) {
        $live = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
        if ($live -and $live.ProcessName -eq 'bili-music-core' -and $live.Path -eq $ExePath) {
            Stop-Process -Id $proc.Id -Force
            try { Wait-Process -Id $proc.Id -Timeout 10 -ErrorAction SilentlyContinue } catch {}
            Write-Output "已结束浸泡进程 pid=$($proc.Id)"
        }
    }
    if ($ok -and -not $KeepProfile -and $ProfileRoot -and (Test-Path $ProfileRoot)) {
        Remove-Item $ProfileRoot -Recurse -Force -ErrorAction SilentlyContinue
        Write-Output "已清理临时配置目录: $ProfileRoot"
    }
}

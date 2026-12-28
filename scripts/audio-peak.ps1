# 查询指定进程的 Windows 音频会话峰值。用法: pwsh -File scripts/audio-peak.ps1 -ProcessId 1234 [-Samples 5]
param(
    [Parameter(Mandatory = $true)][int]$ProcessId,
    [int]$Samples = 5,
    [int]$IntervalMs = 200
)
$ErrorActionPreference = 'Stop'
Add-Type -Path (Join-Path $PSScriptRoot 'AudioPeak.cs')
$peaks = @()
$foundAny = $false
for ($i = 0; $i -lt $Samples; $i++) {
    $found = $false
    $peak = [AudioPeak.Probe]::GetPeakForProcess([uint32]$ProcessId, [ref]$found)
    if ($found) { $foundAny = $true }
    $peaks += [Math]::Round($peak, 4)
    if ($i -lt ($Samples - 1)) { [System.Threading.Thread]::Sleep($IntervalMs) }
}
$max = ($peaks | Measure-Object -Maximum).Maximum
Write-Output ("pid={0} session_found={1} peaks=[{2}] max_peak={3}" -f $ProcessId, $foundAny, ($peaks -join ', '), $max)

# 生成 Phase 0 测试音频：6 秒 440Hz 正弦波（立体声 44.1kHz 16-bit PCM WAV，带淡入淡出避免爆音）
$ErrorActionPreference = 'Stop'
$outPath = Join-Path $PSScriptRoot '..\assets\test-tone.wav'
$outDir = Split-Path -Parent $outPath
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$sampleRate = 44100
$channels = 2
$seconds = 6
$frames = $sampleRate * $seconds
$bitsPerSample = 16
$byteRate = $sampleRate * $channels * ($bitsPerSample / 8)
$blockAlign = $channels * ($bitsPerSample / 8)
$dataSize = $frames * $blockAlign

$fs = [System.IO.File]::Create($outPath)
$bw = New-Object System.IO.BinaryWriter($fs)

# RIFF header
$bw.Write([char[]]'RIFF')
$bw.Write([int](36 + $dataSize))
$bw.Write([char[]]'WAVE')
$bw.Write([char[]]'fmt ')
$bw.Write([int]16)
$bw.Write([int16]1)
$bw.Write([int16]$channels)
$bw.Write([int]$sampleRate)
$bw.Write([int]$byteRate)
$bw.Write([int16]$blockAlign)
$bw.Write([int16]$bitsPerSample)
$bw.Write([char[]]'data')
$bw.Write([int]$dataSize)

$fadeFrames = [int]($sampleRate * 0.05)
$amp = 0.3
$twoPi = 2.0 * [Math]::PI
for ($i = 0; $i -lt $frames; $i++) {
    $t = $i / $sampleRate
    $env = 1.0
    if ($i -lt $fadeFrames) { $env = $i / $fadeFrames }
    elseif ($i -gt ($frames - $fadeFrames)) { $env = ($frames - $i) / $fadeFrames }
    $value = $env * $amp * [Math]::Sin($twoPi * 440.0 * $t)
    $sample = [int16]($value * 32767)
    $bw.Write($sample)
    $bw.Write($sample)
}
$bw.Dispose()
$fs.Dispose()
Write-Output "已生成: $outPath ($((Get-Item $outPath).Length) bytes)"

# 构建限时测试包：设置 BILI_TEST_BUILD_DAYS 让程序内置到期时间（按打包当天 + N 天，UTC+8 零点到期）。
# 用法：pwsh scripts/build-test-package.ps1 -Days 10
param(
    [int]$Days = 10,
    [string]$OutDir = "dist"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if ($Days -le 0) {
    throw "Days 必须大于 0"
}

$env:BILI_TEST_BUILD_DAYS = "$Days"
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build 失败"
    }
} finally {
    Remove-Item Env:BILI_TEST_BUILD_DAYS -ErrorAction SilentlyContinue
}

$versionLine = Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
$version = $versionLine.Matches[0].Groups[1].Value
$exe = Join-Path $root "target/release/bili-music-core.exe"
if (-not (Test-Path $exe)) {
    throw "缺少 $exe"
}

New-Item -ItemType Directory -Force -Path (Join-Path $root $OutDir) | Out-Null
$dest = Join-Path $root "$OutDir/bili-music-core-v$version-test-${Days}d-win-x64.exe"
Copy-Item $exe $dest -Force

$expires = (Get-Date).Date.AddDays($Days).ToString("yyyy-MM-dd")
Write-Host "已生成测试包：$dest"
Write-Host "有效期：打包后 $Days 天，$expires 零点到期（到期后启动或每小时检查时提示并退出）"

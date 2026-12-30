# 生成并签名自动更新清单 latest.json
# 用法：pwsh -File scripts/gen-latest-json.ps1 [-Notes "本次更新说明"] [-Exe <更新 exe 路径>] [-SignExe <已构建的 update-sign 路径>]
#       先产出 dist\bili-music-core-v{版本}-win-x64.exe（CI 由 release workflow 复制）
#
# 依赖：私钥 %USERPROFILE%\.bili-music-core\update.key（由 cargo run --example update-keygen 生成）
# 产物：dist\latest.json（与更新 exe 一起上传到同一个 Release）
param(
    [string]$Notes = "",
    [string]$Exe = "",
    [string]$SignExe = ""
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$m = Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1
if (-not $m) { throw "无法从 Cargo.toml 读取版本号" }
$ver = $m.Matches[0].Groups[1].Value
$asset = "bili-music-core-v$ver-win-x64.exe"
if (-not $Exe) { $Exe = Join-Path $root "dist\$asset" }
if (-not (Test-Path $Exe)) { throw "找不到 $Exe，请先构建并复制更新 exe" }
# 守门：更新资产文件名必须与版本对应，避免把别的 exe 签进清单。
if ((Split-Path -Leaf $Exe) -ne $asset) { throw "更新 exe 文件名应为 $asset（当前 $(Split-Path -Leaf $Exe)）" }

$repo = "bd-dxg/bili-music-core"
$sha = (Get-FileHash $Exe -Algorithm SHA256).Hash.ToLower()
Write-Host "版本：$ver"
Write-Host "更新包：$asset"
Write-Host "SHA256：$sha"

# 签名：与客户端 Manifest::payload() 的载荷格式保持一致（标签 + 版本 + 小写摘要）
$signArgs = @('--version', $ver, '--sha256', $sha)
if ($SignExe) {
    if (-not (Test-Path $SignExe)) { throw "找不到签名工具 $SignExe" }
    $sig = (& $SignExe @signArgs 2>&1 | Select-Object -Last 1)
}
else {
    $sig = (cargo run --quiet --example update-sign -- @signArgs 2>&1 | Select-Object -Last 1)
}
if ($LASTEXITCODE -ne 0 -or -not $sig) {
    throw "签名失败（检查私钥 %USERPROFILE%\.bili-music-core\update.key 是否存在）：$sig"
}
$sig = "$sig".Trim()
if ($sig.Length -ne 128) { throw "签名长度异常：$($sig.Length)" }
Write-Host "签名：$($sig.Substring(0,16))...(共 128 字符)"

# 清单里的 url 用 GitHub 规范地址：加速前缀由客户端按可用镜像套用，
# 换镜像域名时不需要重新发版。
$url = "https://github.com/$repo/releases/download/v$ver/$asset"
$pubDate = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")

$manifest = [ordered]@{
    version   = $ver
    pub_date  = $pubDate
    notes     = $Notes
    url       = $url
    sha256    = $sha
    signature = $sig
}
$out = Join-Path $root "dist\latest.json"
New-Item -ItemType Directory -Path (Split-Path -Parent $out) -Force | Out-Null
$manifest | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 $out

# 自检：四项一致（清单版本 / 签名绑定版本 / 包文件名 / Cargo.toml 版本）
if ($manifest.version -ne $ver) { throw "清单版本与 Cargo.toml 不一致" }
if (-not $manifest.url.EndsWith($asset)) { throw "清单 url 与包文件名不一致：$($manifest.url)" }
if ($manifest.sha256 -notmatch '^[0-9a-f]{64}$') { throw "清单摘要格式异常：$($manifest.sha256)" }
if ($manifest.signature.Length -ne 128) { throw "签名长度异常：$($manifest.signature.Length)" }

Write-Host ""
Write-Host "产物：dist\latest.json"
Write-Host "下一步：对 dist\latest.json 跑内置公钥验签，再上传 Release 资产"

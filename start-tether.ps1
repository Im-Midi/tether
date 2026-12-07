# Tether. 纯原生 Windows 客户端一键启动脚本（无需浏览器 / 无需 Web 服务）
param(
    [switch]$LanServer
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $Root

$BinDir = Join-Path $Root "release-builds\windows"
$ServerExe = Join-Path $BinDir "tether-server.exe"
$ClientExe = Join-Path $BinDir "Tether-Windows-Portable.exe"

if (-not (Test-Path $ClientExe)) {
    Write-Host "[Tether] 未检测到 Release 包，回退检查 target\release\tether-desktop.exe ..." -ForegroundColor Yellow
    $ClientExe = Join-Path $Root "target\release\tether-desktop.exe"
}

$BindAddr = if ($LanServer) { "0.0.0.0:9440" } else { "127.0.0.1:9440" }

if (Test-Path $ServerExe) {
    $running = Get-Process -Name "tether-server" -ErrorAction SilentlyContinue
    if (-not $running) {
        Write-Host "[Tether] 启动本地协调与零知盲中继服 ($BindAddr)..." -ForegroundColor Green
        Start-Process -FilePath $ServerExe -ArgumentList "--bind $BindAddr --stun-port 9441 --data-dir .runtime/server --unlimited" -WindowStyle Minimized
        Start-Sleep -Milliseconds 500
    }
}

Write-Host "[Tether] 启动 Windows 原生无边框客户端..." -ForegroundColor Cyan
Start-Process -FilePath $ClientExe

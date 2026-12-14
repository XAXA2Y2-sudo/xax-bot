#!/usr/bin/env pwsh
<#
.SYNOPSIS
    X2Y2 Bot - One-command startup script
.DESCRIPTION
    Starts validator, bot, and opens dashboard in one command.
#>

param(
    [switch]$NoBrowser,
    [switch]$ValidatorOnly,
    [switch]$BotOnly
)

$ErrorActionPreference = "Stop"

Write-Host "╔══════════════════════════════════════════════════════════╗" -ForegroundColor Cyan
Write-Host "║                    X2Y2 AUTONOMOUS BOT                      ║" -ForegroundColor Cyan
Write-Host "║              One-Command Production Startup                 ║" -ForegroundColor Cyan
Write-Host "╚══════════════════════════════════════════════════════════╝" -ForegroundColor Cyan
Write-Host ""

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Definition
$botExe = "$scriptDir\target\release\xax-bot.exe"
$validatorExe = "solana-test-validator.exe"
$ledgerPath = "D:\test-ledger"
$rpcPort = 8899
$wsPort = 8900
$webPort = 8080

# Check if bot binary exists
if (-not (Test-Path $botExe)) {
    Write-Host "Building release binary..." -ForegroundColor Yellow
    cargo build --release
    if ($LASTEXITCODE -ne 0) {
        Write-Error "Build failed!"
        exit 1
    }
}

# Function to check if port is in use
function Test-Port {
    param($port)
    try {
        $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::IPv6Loopback, $port)
        $listener.Start()
        $listener.Stop()
        return $false
    }
    catch {
        return $true
    }
}

# Start validator if not running
$validatorProcess = $null
if (-not $BotOnly) {
    if (-not (Test-Port $rpcPort)) {
        Write-Host "Starting Solana validator on port $rpcPort..." -ForegroundColor Yellow

        $validatorArgs = @(
            "--reset",
            "--ledger", $ledgerPath,
            "--rpc-port", $rpcPort.ToString(),
            "--bind-address", "127.0.0.1",
            "--no-voting",
            "--no-shred-stream"
        )

        $validatorProcess = Start-Process -FilePath $validatorExe -ArgumentList $validatorArgs `
            -WindowStyle Hidden -PassThru

        # Wait for validator to be ready
        Write-Host "Waiting for validator to be ready..." -ForegroundColor Yellow
        $maxWait = 30
        $waited = 0
        while (-not (Test-Port $rpcPort) -and $waited -lt $maxWait) {
            Start-Sleep -Seconds 1
            $waited++
            Write-Host "." -NoNewline -ForegroundColor Gray
        }
        Write-Host ""

        if (Test-Port $rpcPort) {
            Write-Host "Validator ready on port $rpcPort" -ForegroundColor Green
        }
        else {
            Write-Error "Validator failed to start on port $rpcPort"
            exit 1
        }
    }
    else {
        Write-Host "Validator already running on port $rpcPort" -ForegroundColor Green
    }
}

if ($ValidatorOnly) {
    Write-Host "Validator running. Press Ctrl+C to stop." -ForegroundColor Cyan
    try { while ($true) { Start-Sleep -Seconds 10 } }
    finally { if ($validatorProcess) { Stop-Process $validatorProcess.Id -Force } }
    exit 0
}

# Start bot with web server
Write-Host "Starting X2Y2 Bot with Web UI..." -ForegroundColor Yellow

$botArgs = @("--web", "--rpc-url", "http://127.0.0.1:8899")

$botProcess = Start-Process -FilePath $botExe -ArgumentList $botArgs `
    -WorkingDirectory $scriptDir `
    -WindowStyle Normal -PassThru

# Wait for bot to start and verify it's running
Write-Host "Waiting for bot to start..." -ForegroundColor Yellow
$maxWait = 30
$waited = 0
$botStarted = $false

while ($waited -lt $maxWait) {
    Start-Sleep -Seconds 1
    $waited++

    # Check if process is still running
    if ($botProcess.HasExited) {
        Write-Error "Bot process exited unexpectedly with code $($botProcess.ExitCode)"
        exit 1
    }

    if (Test-Port $webPort) {
        $botStarted = $true
        break
    }

    Write-Host "." -NoNewline -ForegroundColor Gray
}
Write-Host ""

if (-not $botStarted) {
    Write-Error "Bot failed to start on port $webPort within $maxWait seconds"
    if (-not $botProcess.HasExited) {
        Stop-Process -Id $botProcess.Id -Force -ErrorAction SilentlyContinue
    }
    exit 1
}

Write-Host "Bot ready on port $webPort" -ForegroundColor Green

# Open browser
if (-not $NoBrowser) {
    $url = "http://127.0.0.1:$webPort"
    Write-Host "Opening dashboard: $url" -ForegroundColor Cyan
    Start-Process $url
}

Write-Host ""
Write-Host "╔══════════════════════════════════════════════════════════╗" -ForegroundColor Cyan
Write-Host "║  X2Y2 BOT RUNNING - Dashboard: http://127.0.0.1:$webPort   ║" -ForegroundColor Cyan
Write-Host "║  Press Ctrl+C to stop everything                            ║" -ForegroundColor Cyan
Write-Host "╚══════════════════════════════════════════════════════════╝" -ForegroundColor Cyan
Write-Host ""

# Wait for bot process and handle cleanup
try {
    $botProcess.WaitForExit()
}
finally {
    Write-Host "`nShutting down..." -ForegroundColor Yellow
    if ($validatorProcess -and -not $validatorProcess.HasExited) {
        Write-Host "Stopping validator..." -ForegroundColor Yellow
        Stop-Process -Id $validatorProcess.Id -Force -ErrorAction SilentlyContinue
    }
    if ($botProcess -and -not $botProcess.HasExited) {
        Stop-Process -Id $botProcess.Id -Force -ErrorAction SilentlyContinue
    }
    Write-Host "Shutdown complete." -ForegroundColor Green
}
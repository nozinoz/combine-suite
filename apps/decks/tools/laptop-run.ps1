<#
.SYNOPSIS
  Start, stop and check Harvesta or Traktor test runs on the laptop, from an SSH session.

.DESCRIPTION
  Programs started directly over SSH on Windows have no desktop: no window, and audio may not
  reach the DB2. This script instead launches the app as a scheduled task in the signed-in
  user's own session, so it behaves exactly as if started from the Start menu.

  Each run gets a folder under runs\ (not committed) holding run.json, stdout.log, stderr.log,
  stats.csv (CPU and memory every 10 s), pid.txt and, once the app exits, exit.txt.

.EXAMPLE
  .\tools\laptop-run.ps1 start -App harvesta -Build
  .\tools\laptop-run.ps1 status
  .\tools\laptop-run.ps1 stop
  .\tools\laptop-run.ps1 start -App traktor -Minutes 60   # a 60-minute run (never over 90), then close and collect
  .\tools\laptop-run.ps1 list
  .\tools\laptop-run.ps1 start -Exe 'C:\Program Files\Harvesta\harvesta.exe' -AppEnv HARVESTA_UPDATE_URL=http://localhost:8787/harvesta-latest.txt
#>
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateSet('start', 'stop', 'status', 'list')]
    [string]$Action,

    [ValidateSet('harvesta', 'traktor')]
    [string]$App = 'harvesta',

    # Run folder name. Defaults to a timestamp for start, and the latest run otherwise.
    [string]$Name,

    [string[]]$AppArgs = @(),

    # With start: wait this many minutes, then close the app. Never over 90 (the user's soak rule (17 Nov 2026, C:\HvCapture\tools\test-tiers.md): Tier 1 20-30 min, Tier 2 at most 60, Tier 3 at most 90).
    [ValidateRange(0, 90)]
    [int]$Minutes = 0,

    # With start -App harvesta: cargo build --release first.
    [switch]$Build,

    # With start: run this exe instead of the app's usual one (e.g. the installed copy).
    [string]$Exe,

    # With start: environment variables for the app, as NAME=VALUE.
    [string[]]$AppEnv = @()
)

$ErrorActionPreference = 'Stop'
$Repo = Split-Path $PSScriptRoot -Parent
$Runs = Join-Path $Repo 'runs'
$Runner = Join-Path $PSScriptRoot 'laptop-runner.ps1'
$TaskPath = '\Harvesta\'

$Apps = @{
    harvesta = @{
        exe     = Join-Path $Repo 'app\target\release\harvesta.exe'
        workdir = Join-Path $Repo 'app'
        proc    = 'harvesta'
    }
    traktor  = @{
        exe     = 'C:\Program Files\Native Instruments\Traktor Pro 4\Traktor Pro 4.exe'
        workdir = 'C:\Program Files\Native Instruments\Traktor Pro 4'
        proc    = 'Traktor Pro 4'
    }
}

function Get-RunDir {
    if ($Name) {
        $dir = Join-Path $Runs $Name
        if (-not (Test-Path $dir)) { throw "No run named $Name in $Runs" }
        return $dir
    }
    $latest = Get-ChildItem $Runs -Directory -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1
    if (-not $latest) { throw "No runs yet in $Runs" }
    return $latest.FullName
}

# Runs laptop-runner.ps1 inside the signed-in user's desktop session.
function Invoke-InSession([string]$TaskName, [string]$Arguments) {
    # Not $env:USERDOMAIN: over SSH it reads WORKGROUP instead of the PC name.
    $me = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name
    $console = (Get-CimInstance Win32_ComputerSystem).UserName
    if (-not $console) {
        throw 'Nobody is signed in at the laptop. Sign in there first (a locked screen is fine).'
    }
    if ($console -ne $me) {
        throw "The laptop is signed in as $console, but this SSH session is $me. Use the same account for both."
    }
    $action = New-ScheduledTaskAction -Execute 'conhost.exe' `
        -Argument "--headless powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$Runner`" $Arguments"
    $principal = New-ScheduledTaskPrincipal -UserId $me -LogonType Interactive -RunLevel Limited
    # -Priority 4: the normal priority class, as when the user starts the app (Task Scheduler's
    # default, 7, starts it below normal: every laptop check before 7 Nov 12:20 ran that way)
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
        -ExecutionTimeLimit (New-TimeSpan -Hours 8) -MultipleInstances IgnoreNew -Priority 4
    Register-ScheduledTask -TaskPath $TaskPath -TaskName $TaskName -Action $action `
        -Principal $principal -Settings $settings -Force | Out-Null
    Start-ScheduledTask -TaskPath $TaskPath -TaskName $TaskName
}

function Wait-ForFile([string]$Path, [int]$Seconds) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    while (-not (Test-Path $Path)) {
        if ((Get-Date) -gt $deadline) { return $false }
        Start-Sleep -Milliseconds 500
    }
    return $true
}

function Stop-Run([string]$Dir) {
    if (Test-Path (Join-Path $Dir 'exit.txt')) { Write-Output "Already finished: $(Split-Path $Dir -Leaf)"; return }
    Invoke-InSession 'Stop' "-RunDir `"$Dir`" -Close"
    if (Wait-ForFile (Join-Path $Dir 'exit.txt') 60) {
        Write-Output "Stopped $(Split-Path $Dir -Leaf): $(Get-Content (Join-Path $Dir 'exit.txt'))"
    } else {
        Write-Output "Asked $(Split-Path $Dir -Leaf) to close, but it has not exited after 60 s."
    }
}

switch ($Action) {
    'start' {
        $a = $Apps[$App].Clone()
        if ($Exe) { $a.exe = $Exe; $a.workdir = Split-Path $Exe -Parent }
        if ($Build -and $App -eq 'harvesta') {
            cargo build --release --manifest-path (Join-Path $Repo 'app\Cargo.toml')
            if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
        }
        if (-not (Test-Path $a.exe)) { throw "Not found: $($a.exe)  (for Harvesta, add -Build)" }
        if (Get-Process -Name $a.proc -ErrorAction SilentlyContinue) { throw "$App is already running. Stop it first." }

        if (-not $Name) { $Name = '{0}-{1}' -f (Get-Date -Format 'yyyyMMdd-HHmmss'), $App }
        $dir = (New-Item -ItemType Directory -Force (Join-Path $Runs $Name)).FullName
        [ordered]@{
            app     = $App
            exe     = $a.exe
            workdir = $a.workdir
            args    = $AppArgs
            env     = $AppEnv
            started = (Get-Date).ToString('s')
            host    = $env:COMPUTERNAME
            commit  = if (Get-Command git -ErrorAction SilentlyContinue) { git -C $Repo rev-parse --short HEAD 2>$null } else { '' }
        } | ConvertTo-Json | Set-Content (Join-Path $dir 'run.json') -Encoding UTF8

        Invoke-InSession 'Run' "-RunDir `"$dir`""
        if (-not (Wait-ForFile (Join-Path $dir 'pid.txt') 30)) {
            throw "The app did not start within 30 s. Check $dir\stderr.log and Task Scheduler > Harvesta > Run."
        }
        Write-Output "Started $App (PID $(Get-Content (Join-Path $dir 'pid.txt'))), run $Name"

        if ($Minutes -gt 0) {
            Write-Output "Running for $Minutes minutes..."
            Start-Sleep -Seconds ($Minutes * 60)
            Stop-Run $dir
        }
    }
    'stop' { Stop-Run (Get-RunDir) }
    'status' {
        $dir = Get-RunDir
        $run = Get-Content (Join-Path $dir 'run.json') -Raw | ConvertFrom-Json
        Write-Output "Run:     $(Split-Path $dir -Leaf)  ($($run.app), started $($run.started), commit $($run.commit))"
        if (Test-Path (Join-Path $dir 'exit.txt')) {
            Write-Output "State:   finished $(Get-Content (Join-Path $dir 'exit.txt'))"
        } elseif (Test-Path (Join-Path $dir 'pid.txt')) {
            $id = [int](Get-Content (Join-Path $dir 'pid.txt'))
            $alive = [bool](Get-Process -Id $id -ErrorAction SilentlyContinue)
            Write-Output "State:   $(if ($alive) { 'running' } else { 'not running, no exit recorded' }) (PID $id)"
        } else {
            Write-Output 'State:   starting'
        }
        $stats = Join-Path $dir 'stats.csv'
        if (Test-Path $stats) { Write-Output "Latest:  $(Get-Content $stats -Tail 1)  (time,cpu%,ws MB,private MB,handles,threads)" }
        $err = Join-Path $dir 'stderr.log'
        if ((Test-Path $err) -and (Get-Item $err).Length -gt 0) {
            Write-Output '--- stderr (last 15 lines) ---'
            Get-Content $err -Tail 15
        }
    }
    'list' {
        Get-ChildItem $Runs -Directory -ErrorAction SilentlyContinue | Sort-Object Name | ForEach-Object {
            $state = if (Test-Path (Join-Path $_.FullName 'exit.txt')) { 'finished' } else { 'running or stopped' }
            '{0}  {1}' -f $_.Name, $state
        }
    }
}

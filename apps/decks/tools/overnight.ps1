<#
.SYNOPSIS
  The unattended overnight tests on the laptop (HV-013, HV-023, HV-032), one after another.

.DESCRIPTION
  Started once from an SSH session with "start": it registers a one-off scheduled task that runs
  this script again ("chain") in the signed-in user's session, so the chain keeps going when the
  SSH session ends. The chain runs each stage through laptop-run.ps1 and waits for it to end:

    traktor   Traktor runs for -TraktorMinutes (the user loads, loops and plays two tracks and
              starts its recorder), then it is closed.
    stall     Harvesta soak with HARVESTA_RIDE_OUT_MS=400 (the old behaviour that got the DB2
              stuck), to test the automatic reset on a real stall.
    soak1/2   Harvesta soaks with the normal settings (the acceptance runs): -SoakMinutes each,
              default 60, never over 90.

  After each Harvesta stage the chain reads that stage's health log. If Windows refused or put
  off a DB2 reset, or no reset could be tried, it stops there (overnight-stop.txt says why): the
  DB2 is then stuck until it is power-cycled, and the later stages would test nothing.
  Progress goes to runs\overnight-<date>\chain.log. Nothing is changed besides the test tasks in
  Task Scheduler > Harvesta (removed with "clean").

.EXAMPLE
  .\tools\overnight.ps1 start -TraktorMinutes 70
  .\tools\overnight.ps1 status
  .\tools\overnight.ps1 clean
#>
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateSet('start', 'chain', 'status', 'clean')]
    [string]$Action,

    [string]$Exe = 'C:\Program Files\Harvesta\harvesta.exe',
    [string]$TraktorExe = 'C:\Program Files\Native Instruments\Traktor Pro 3\Traktor.exe',
    [int]$TraktorMinutes = 70,
    [int]$StallMinutes = 60,
    [int]$SoakMinutes = 60,
    [string]$Dir
)

$ErrorActionPreference = 'Stop'

# The app's health logs: %APPDATA%\Harvesta\logs, or, until the app has moved its data folder
# there (HV-045), the folder of v0.4.7 and earlier (as app/src/datafolder.rs chooses). Looked up
# each time, as the move can happen while this runs.
function Get-HarvestaLogs {
    $new = Join-Path $env:APPDATA 'Harvesta'
    $old = Join-Path $env:APPDATA 'BakeryDJ'
    $moving = Test-Path (Join-Path $new '.move-in-progress')
    if ((Test-Path $old) -and ($moving -or -not (Test-Path $new))) { return (Join-Path $old 'logs') }
    return (Join-Path $new 'logs')
}
$Repo = Split-Path $PSScriptRoot -Parent
$Run = Join-Path $PSScriptRoot 'laptop-run.ps1'
$TaskPath = '\Harvesta\'
$TaskName = 'Overnight'

# the soak cap: no stage longer than 90 minutes
if ($Action -in 'start', 'chain') {
    foreach ($m in @(@('TraktorMinutes', $TraktorMinutes), @('StallMinutes', $StallMinutes), @('SoakMinutes', $SoakMinutes))) {
        if ($m[1] -gt 90) { throw "Refused: -$($m[0]) $($m[1]) is over 90 minutes. The user's soak rule (17 Nov 2026, C:\HvCapture\tools\test-tiers.md): Tier 1 20-30 min, Tier 2 at most 60, Tier 3 at most 90. A longer test is run by the user." }
    }
}

function Log([string]$Text) {
    $line = '{0}  {1}' -f (Get-Date -Format 's'), $Text
    Add-Content (Join-Path $Dir 'chain.log') $line
}

# Run one stage through laptop-run.ps1 and wait for it to end (closing it at its time limit).
function Invoke-Stage([string]$Name, [string]$App, [string]$StageExe, [string[]]$AppArgs, [string[]]$AppEnv, [int]$Minutes) {
    $runName = '{0}-{1}' -f (Split-Path $Dir -Leaf), $Name
    $started = Get-Date
    Log "stage $Name starting ($App, $Minutes min, args: $($AppArgs -join ' '), env: $($AppEnv -join ' '))"
    $p = @{ App = $App; Name = $runName; Exe = $StageExe }
    if ($AppArgs) { $p.AppArgs = $AppArgs }
    if ($AppEnv) { $p.AppEnv = $AppEnv }
    & $Run start @p | ForEach-Object { Log "  $_" }
    $runDir = Join-Path $Repo "runs\$runName"
    $deadline = $started.AddMinutes($Minutes + 10)
    $closeAt = $started.AddMinutes($Minutes)
    while (-not (Test-Path (Join-Path $runDir 'exit.txt'))) {
        if ((Get-Date) -gt $closeAt) {
            Log "  $Name reached its $Minutes minutes: closing it"
            & $Run stop -Name $runName | ForEach-Object { Log "  $_" }
            $closeAt = $deadline
        }
        if ((Get-Date) -gt $deadline) { Log "  $Name did not exit"; break }
        Start-Sleep -Seconds 30
    }
    if (Test-Path (Join-Path $runDir 'exit.txt')) { Log "  $Name ended: $(Get-Content (Join-Path $runDir 'exit.txt'))" }
    return $started
}

# The health log Harvesta began during this stage, and whether a DB2 reset failed in it.
function Test-Stage([string]$Name, [datetime]$Started) {
    $log = Get-ChildItem (Get-HarvestaLogs) -Filter 'health-*.jsonl' | Where-Object { $_.CreationTime -ge $Started.AddSeconds(-5) } | Sort-Object CreationTime | Select-Object -First 1
    if (-not $log) { Log "  $Name wrote no health log"; return 'no health log' }
    $resets = @(Get-Content $log.FullName | Where-Object { $_ -match '"event":"(db2_reset|stream_gap|device_stalled|device_reopened)"' -and $_ -notmatch 'no callback at all' })
    Log "  $Name health log $($log.Name): $($resets.Count) stall/gap/reset events"
    foreach ($r in $resets | Select-Object -Last 12) { Log "    $r" }
    $bad = $resets | Where-Object { $_ -match 'the restart did not happen|cannot reset|still silent after the reset' } | Select-Object -First 1
    if ($bad) { return $bad }
    return $null
}

switch ($Action) {
    'start' {
        if (-not $Dir) { $Dir = Join-Path $Repo ('runs\overnight-{0}' -f (Get-Date -Format 'yyyyMMdd-HHmm')) }
        New-Item -ItemType Directory -Force $Dir | Out-Null
        $me = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name
        $arg = "--headless powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$PSCommandPath`" chain -Dir `"$Dir`" -Exe `"$Exe`" -TraktorExe `"$TraktorExe`" -TraktorMinutes $TraktorMinutes -StallMinutes $StallMinutes -SoakMinutes $SoakMinutes"
        $taskAction = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument $arg
        # the user's own session (laptop-run.ps1 needs it); elevated so it may register the run tasks
        $principal = New-ScheduledTaskPrincipal -UserId $me -LogonType Interactive -RunLevel Highest
        $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours 12) -MultipleInstances IgnoreNew
        Register-ScheduledTask -TaskPath $TaskPath -TaskName $TaskName -Action $taskAction -Principal $principal -Settings $settings -Force | Out-Null
        Start-ScheduledTask -TaskPath $TaskPath -TaskName $TaskName
        Write-Output "Overnight chain started: $Dir\chain.log"
    }
    'chain' {
        trap {
            Log "chain FAILED: $_"
            Set-Content (Join-Path $Dir 'overnight-stop.txt') "the chain failed: $_"
            break
        }
        Log "chain starts: traktor $TraktorMinutes min, stall test $StallMinutes min, 2 x $SoakMinutes min soaks"
        if ($TraktorMinutes -gt 0) {
            Invoke-Stage 'traktor' 'traktor' $TraktorExe @() @() $TraktorMinutes | Out-Null
        }
        $stages = @(
            @{ name = 'stall'; minutes = $StallMinutes; env = @('HARVESTA_RIDE_OUT_MS=400') },
            @{ name = 'soak1'; minutes = $SoakMinutes; env = @() },
            @{ name = 'soak2'; minutes = $SoakMinutes; env = @() }
        )
        foreach ($s in $stages) {
            $t = Invoke-Stage $s.name 'harvesta' $Exe @('--soak', "$($s.minutes)") $s.env ($s.minutes + 2)
            $bad = Test-Stage $s.name $t
            if ($bad) {
                Set-Content (Join-Path $Dir 'overnight-stop.txt') "stopped after $($s.name): $bad"
                Log "chain STOPS after $($s.name): $bad"
                return
            }
            Start-Sleep -Seconds 20
        }
        Log 'chain done'
    }
    'status' {
        $d = if ($Dir) { $Dir } else { (Get-ChildItem (Join-Path $Repo 'runs') -Directory -Filter 'overnight-*' | Sort-Object Name | Select-Object -Last 1).FullName }
        Get-Content (Join-Path $d 'chain.log') -Tail 25
        if (Test-Path (Join-Path $d 'overnight-stop.txt')) { Get-Content (Join-Path $d 'overnight-stop.txt') }
    }
    'clean' {
        foreach ($n in $TaskName, 'Run', 'Stop') {
            Unregister-ScheduledTask -TaskPath $TaskPath -TaskName $n -Confirm:$false -ErrorAction SilentlyContinue
        }
        Write-Output 'Removed the test tasks (Overnight, Run, Stop).'
    }
}

<#
.SYNOPSIS
  HV-032: the unattended gig-configuration soak on the laptop, with the USB and kernel traces.

.DESCRIPTION
  Started once from an SSH session with "start" (elevated). It registers a one-off scheduled task
  that runs this script again ("chain") in the signed-in user's session, so the run goes on with
  Wi-Fi off and no SSH. The chain:

    1. starts the circular USB trace and the xperf kernel trace (tools\usbtrace.ps1 start -Xperf);
    2. starts the Harvesta soak (-SoakMinutes, default 60, never over 90) through laptop-run.ps1, with
       HARVESTA_WITNESS=1 (the port cycle is on by default from v0.4.2; the spinning witness of
       v0.4.4 is left off: at idle priority it measured other threads, soak of 7 Nov);
    3. watches the health log (tools\usbtrace.ps1 watch -Xperf): the first 3 slow callbacks or
       callback gaps each get a kernel trace of their own (kernel-glitch-N.etl), and at the first
       stall in mid-set both traces stop about 30 s later, so they hold the stall;
    4. waits for the soak to end, stops the traces if no stall stopped them, and writes done.txt.

  With -Segments (from v0.4.7, the test window of 8 Nov), steps 1-4 run once per segment, back to
  back, each in runs\soak-gig-<date>\<segment>\ with its own traces, health.jsonl and stats.csv,
  and its own extra environment (e.g. HARVESTA_AUDIO_CPU0=1). The chain holds its own keep-awake
  request for the whole run, so the seconds between segments cannot end in Modern Standby.

  No vendor request is sent to the DB2 (no -FwVer: the port cycle is on). Progress goes to
  runs\soak-gig-<date>\chain.log. Nothing else changes besides the test tasks in Task Scheduler >
  Harvesta (removed with "clean").

  THE SOAK CAP (the user's soak rule (17 Nov 2026, C:\HvCapture\tools\test-tiers.md): Tier 1 20-30 min, Tier 2 at most 60, Tier 3 at most 90):
  Tier 1 (fixes), Tier 2 (engine, audio, stems, memory) and Tier 3 (feature releases) are the only
  lengths. A -SoakMinutes over 90 is refused, and so are -Segments that add up to more than 90 minutes.

.EXAMPLE
  .\tools\soak-unattended.ps1 start
  .\tools\soak-unattended.ps1 start -SoakMinutes 20 -KernelMB 2048 -Segments 'A1;B1:HARVESTA_AUDIO_CPU0=1;A2;B2:HARVESTA_AUDIO_CPU0=1'   # 4 x 20 = 80 minutes
  .\tools\soak-unattended.ps1 status
  .\tools\soak-unattended.ps1 clean
#>
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateSet('start', 'chain', 'status', 'clean')]
    [string]$Action,

    [string]$Exe = 'C:\Program Files\Harvesta\harvesta.exe',
    [int]$SoakMinutes = 60,
    [string]$Dir,
    # Segments run back to back, each in a folder of its own with its own traces and health log:
    # "A1;B1:HARVESTA_AUDIO_CPU0=1;A2;B2:HARVESTA_AUDIO_CPU0=1" (name, then the extra
    # environment variables after a colon, comma-separated). Empty: one run in -Dir, as before.
    [string]$Segments = '',
    # The kernel trace's circular file per segment (MB); with context switches on, 2048 holds
    # about 45 minutes
    [int]$KernelMB = 1024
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
$Trace = Join-Path $PSScriptRoot 'usbtrace.ps1'
$TaskPath = '\Harvesta\'
$TaskName = 'SoakGig'

# HV-043 for the chain itself: between two segments no Harvesta holds its keep-awake request,
# and after the screen-off timeout the laptop would go into Modern Standby, which throttles this
# script. The request is this process's own (SetThreadExecutionState), nothing else changes, and
# it ends with the chain.
Add-Type -Namespace Harvesta -Name Power -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags);'
function Stay-Awake([bool]$on) {
    # ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED, or ES_CONTINUOUS alone to let go
    $flags = if ($on) { [uint32]'0x80000003' } else { [uint32]'0x80000000' }
    [void][Harvesta.Power]::SetThreadExecutionState($flags)
}

# "A1;B1:X=1,Y=2" -> @{Name='A1'; Env=@()}, @{Name='B1'; Env=@('X=1','Y=2')}
function Get-Segments([string]$text) {
    if (-not $text) { return @(@{ Name = ''; Env = @() }) }
    @($text.Split(';') | Where-Object { $_.Trim() } | ForEach-Object {
        $name, $rest = $_.Trim().Split(':', 2)
        @{ Name = $name.Trim(); Env = @(if ($rest) { $rest.Split(',') | ForEach-Object { $_.Trim() } | Where-Object { $_ } }) }
    })
}

function Log([string]$Text) {
    $line = '{0}  {1}' -f (Get-Date -Format 'o'), $Text
    Add-Content (Join-Path $Dir 'chain.log') $line
}

# the soak cap: one soak, and all the segments together, within 90 minutes
if ($Action -in 'start', 'chain') {
    $segCount = @(Get-Segments $Segments).Count
    $total = $segCount * $SoakMinutes
    if ($SoakMinutes -gt 90 -or $total -gt 90) {
        throw "Refused: this soak would run $total minutes ($segCount segment(s) of $SoakMinutes). The user's soak rule (17 Nov 2026, C:\HvCapture\tools\test-tiers.md): Tier 1 20-30 min, Tier 2 at most 60, Tier 3 at most 90, and never more in total. A longer test is run by the user."
    }
}

switch ($Action) {
    'start' {
        if (Get-Process harvesta, Traktor* -ErrorAction SilentlyContinue) { throw 'Harvesta or Traktor is running: close it first.' }
        $xperf = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\Windows Performance Toolkit\xperf.exe'
        if (-not (Test-Path $xperf)) { throw "xperf not found ($xperf): install the Windows Performance Toolkit first" }
        if (-not $Dir) { $Dir = Join-Path $Repo ('runs\soak-gig-{0}' -f (Get-Date -Format 'yyyyMMdd-HHmm')) }
        New-Item -ItemType Directory -Force $Dir | Out-Null
        $me = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name
        $arg = "--headless powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$PSCommandPath`" chain -Dir `"$Dir`" -Exe `"$Exe`" -SoakMinutes $SoakMinutes -KernelMB $KernelMB"
        if ($Segments) { $arg += " -Segments `"$Segments`"" }
        $taskAction = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument $arg
        # the user's own session (laptop-run.ps1 needs it); elevated for the traces
        $principal = New-ScheduledTaskPrincipal -UserId $me -LogonType Interactive -RunLevel Highest
        $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours 8) -MultipleInstances IgnoreNew
        Register-ScheduledTask -TaskPath $TaskPath -TaskName $TaskName -Action $taskAction -Principal $principal -Settings $settings -Force | Out-Null
        Start-ScheduledTask -TaskPath $TaskPath -TaskName $TaskName
        Write-Output "Unattended soak started: $Dir\chain.log"
    }
    'chain' {
        trap {
            Log "chain FAILED: $_"
            Set-Content (Join-Path $Dir 'done.txt') "the chain failed: $_"
            & $Trace stop -Dir $script:SegDir -Xperf 2>&1 | ForEach-Object { Log "  $_" }
            Stay-Awake $false
            break
        }
        $script:SegDir = $Dir
        $segs = @(Get-Segments $Segments)
        Stay-Awake $true
        Log "chain starts: $($segs.Count) segment(s) of $SoakMinutes min, $Exe, HARVESTA_WITNESS=1; kernel trace $KernelMB MB; the chain keeps the computer awake"
        foreach ($seg in $segs) {
            $segDir = if ($seg.Name) { Join-Path $Dir $seg.Name } else { $Dir }
            $script:SegDir = $segDir
            New-Item -ItemType Directory -Force $segDir | Out-Null
            $runName = if ($seg.Name) { "$(Split-Path $Dir -Leaf)-$($seg.Name)" } else { Split-Path $Dir -Leaf }
            $appEnv = @('HARVESTA_WITNESS=1') + $seg.Env
            Log "segment $(if ($seg.Name) { $seg.Name } else { '(one)' }): $($appEnv -join ', ')"
            & $Trace start -Dir $segDir -MaxMB 1024 -KernelMB $KernelMB -Xperf | ForEach-Object { Log "  $_" }
            & $Run start -Exe $Exe -AppArgs '--soak', "$SoakMinutes" -AppEnv $appEnv -Name $runName | ForEach-Object { Log "  $_" }
            Start-Sleep -Seconds 10
            # the watch ends at the first stall in mid-set, after stopping both traces
            $watchLog = Join-Path $segDir 'watch.log'
            $watch = Start-Process powershell.exe -PassThru -WindowStyle Hidden -RedirectStandardOutput $watchLog -RedirectStandardError (Join-Path $segDir 'watch-err.log') `
                -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$Trace`"", 'watch', '-Dir', "`"$segDir`"", '-KernelMB', "$KernelMB", '-Xperf'
            Log "  watch started (pid $($watch.Id))"
            $runDir = Join-Path $Repo "runs\$runName"
            $deadline = (Get-Date).AddMinutes($SoakMinutes + 15)
            while (-not (Test-Path (Join-Path $runDir 'exit.txt'))) {
                if ((Get-Date) -gt $deadline) {
                    Log "  the soak did not end in time: closing it"
                    & $Run stop -Name $runName | ForEach-Object { Log "  $_" }
                    break
                }
                Start-Sleep -Seconds 30
            }
            if (Test-Path (Join-Path $runDir 'exit.txt')) { Log "  soak ended: $(Get-Content (Join-Path $runDir 'exit.txt'))" }
            if (-not $watch.HasExited) {
                # no stall: the traces are still running
                Stop-Process -Id $watch.Id -Force -ErrorAction SilentlyContinue
                Log '  no stall seen: stopping the traces'
                & $Trace stop -Dir $segDir -Xperf | ForEach-Object { Log "  $_" }
            } else {
                Log "  the watch ended: $(Get-Content $watchLog -Tail 3 -ErrorAction SilentlyContinue)"
                # a watch that failed leaves the traces running: stop them
                logman query HarvestaUSB -ets *> $null
                if ($LASTEXITCODE -eq 0) {
                    Log '  the USB trace was still running: stopping the traces'
                    & $Trace stop -Dir $segDir -Xperf | ForEach-Object { Log "  $_" }
                }
            }
            # this segment's health log and the run's stats beside its traces
            $health = Get-ChildItem (Get-HarvestaLogs) -Filter 'health-*.jsonl' | Sort-Object LastWriteTime | Select-Object -Last 1
            if ($health) { Copy-Item $health.FullName (Join-Path $segDir 'health.jsonl') -Force; Log "  health log: $($health.Name)" }
            foreach ($f in 'stats.csv', 'exit.txt') {
                # without -Segments the run folder is the segment folder: nothing to copy
                if ((Test-Path (Join-Path $runDir $f)) -and ($runDir.TrimEnd('') -ne $segDir.TrimEnd(''))) { Copy-Item (Join-Path $runDir $f) $segDir -Force }
            }
        }
        Stay-Awake $false
        Set-Content (Join-Path $Dir 'done.txt') "done $(Get-Date -Format o)"
        Log 'chain done'
    }
    'status' {
        $d = if ($Dir) { $Dir } else { (Get-ChildItem (Join-Path $Repo 'runs') -Directory -Filter 'soak-gig-*' | Where-Object { Test-Path (Join-Path $_.FullName 'chain.log') } | Sort-Object Name | Select-Object -Last 1).FullName }
        Get-Content (Join-Path $d 'chain.log') -Tail 25
        if (Test-Path (Join-Path $d 'done.txt')) { Get-Content (Join-Path $d 'done.txt') }
    }
    'clean' {
        Unregister-ScheduledTask -TaskPath $TaskPath -TaskName $TaskName -Confirm:$false -ErrorAction SilentlyContinue
        Write-Output "Removed the $TaskName task."
    }
}

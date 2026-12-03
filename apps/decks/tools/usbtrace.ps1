<#
.SYNOPSIS
  HV-032: Windows' own USB trace on the laptop across a DB2 stall (nothing is installed).

.DESCRIPTION
  Records the USB 3 stack's ETW providers (USBXHCI, UCX, USBHUB3; the DB2 hangs off the Intel
  PCH xHCI controller, root port 9) into a circular file, so the minutes before a stall are kept
  however long the run is. "watch" stops the trace 15 s after Harvesta's health log reports a
  stall, so the file ends just after it. "report" turns the file into CSV with Windows' tracerpt.

    pilot    60 s trace while Harvesta plays: the size per minute and the cost to the callbacks
             (run on 6 Nov: 35 MB a minute, no events lost, no change in the callback times)
    start    start the circular trace (-MaxMB, default 1024: about 29 minutes)
    watch    wait for the next stall in the newest health log, then stop 25 s later
             (-FwVer: at the stall, read the DB2's firmware version once into fwver-at-stall.txt)
    stop     stop the trace

  -Xperf (start, watch, stop): also a circular kernel trace with xperf (Windows Performance
  Toolkit): PROC_THREAD+LOADER+PROFILE+INTERRUPT+DPC, plus (from 7 Nov) WDF_DPC+WDF_INTERRUPT (the
  driver behind a Wdf01000 DPC) and POWER+IDLE_STATES (a silent core reads as idle or stopped),
  plus (from v0.4.6) CSWITCH+DISPATCHER (the context switches and ready-thread events: whether
  a slow callback's thread was running, waiting or ready without a processor),
  1024 MB, into kernel-raw.etl. It is stopped
  with the USB trace (at a stall: about 30 s after it is seen) and merged into kernel.etl.
  With watch it also catches the short glitches (from v0.4.5): 5 s after a "slow_callback" or
  "callback_gap" line, the kernel trace alone is stopped, merged into kernel-glitch-N.etl and
  started again, at most -Glitches times (default 3; about 1 GB each), so a 1 GB circular file
  that holds only the last 40 minutes of a long soak (90 minutes at most) does not lose them.
    report   tracerpt the .etl to CSV and count the events per second around the stall

  Each command needs an elevated shell. The trace session is "HarvestaUSB"; "stop" ends it, and
  a reboot ends it too. Nothing else on the laptop changes.

  Reading the trace: the DB2 is the device 0A4A:FFD2 in the USBXHCI device events (ID 4), and
  its endpoints are in ID 5. While it plays, UCX events 30/31 come 200 times a second and 26/27
  42 times a second, all on the DB2; at a stall, see whether they stop, fail or keep coming.

.EXAMPLE
  .\tools\usbtrace.ps1 pilot
  .\tools\usbtrace.ps1 start -MaxMB 1024   # then start Harvesta, then:
  .\tools\usbtrace.ps1 watch
#>
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateSet('pilot', 'start', 'watch', 'stop', 'report')]
    [string]$Command,
    [int]$MaxMB = 1024,
    # With watch: run tools\db2\db2-fwver.ps1 once the moment a mid-set stall is seen
    [switch]$FwVer,
    # With start, watch and stop: the xperf kernel trace too (HV-032, the 85 ms pauses)
    [switch]$Xperf,
    # With watch -Xperf: how many glitches get a kernel trace of their own
    [int]$Glitches = 3,
    # With start and watch -Xperf: the kernel trace's circular file (MB)
    [int]$KernelMB = 1024,
    [string]$Dir = (Join-Path (Split-Path $PSScriptRoot -Parent) 'runs\usbtrace')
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
$Session = 'HarvestaUSB'
$Providers = @(
    'Microsoft-Windows-USB-USBXHCI',
    'Microsoft-Windows-USB-UCX',
    'Microsoft-Windows-USB-USBHUB3'
)
New-Item -ItemType Directory -Force $Dir | Out-Null
$Etl = Join-Path $Dir 'usb.etl'

function Start-Trace([int]$mb, [string]$mode) {
    $first = $true
    foreach ($p in $Providers) {
        # all keywords, level 5 (verbose): the transfer events are the point
        if ($first) {
            logman start $Session -p $p 0xffffffffffffffff 5 -o $Etl -mode $mode -max $mb -bs 1024 -nb 64 256 -ets | Out-Null
            $first = $false
        } else {
            logman update $Session -p $p 0xffffffffffffffff 5 -ets | Out-Null
        }
    }
    "trace $Session running: $Etl ($mode, $mb MB)"
}

function Stop-Trace {
    logman stop $Session -ets 2>$null | Out-Null
    "trace stopped: $Etl ($([math]::Round((Get-Item $Etl).Length / 1MB, 1)) MB)"
    if ($Xperf) { Stop-Kernel }
}

$KernelRaw = Join-Path $Dir 'kernel-raw.etl'
function Get-Xperf {
    $x = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\Windows Performance Toolkit\xperf.exe'
    if (-not (Test-Path $x)) { throw "xperf not found ($x): install the Windows Performance Toolkit first" }
    $x
}
function Start-Kernel {
    # xperf writes its progress to stderr, which PowerShell 5.1 would turn into a stopping error
    $ErrorActionPreference = 'Continue'
    & (Get-Xperf) -on PROC_THREAD+LOADER+PROFILE+INTERRUPT+DPC+WDF_DPC+WDF_INTERRUPT+POWER+IDLE_STATES+CSWITCH+DISPATCHER -BufferSize 1024 -MaxBuffers 256 -MaxFile $KernelMB -FileMode Circular -f $KernelRaw 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "xperf -on failed ($LASTEXITCODE)" }
    "kernel trace running: $KernelRaw (circular, $KernelMB MB)"
}
function Stop-Kernel([string]$name = 'kernel.etl') {
    $x = Get-Xperf
    $ErrorActionPreference = 'Continue'
    & $x -stop 2>&1 | Out-Null
    # the merge adds the image and symbol rundown the analysis needs
    $merged = Join-Path $Dir $name
    & $x -merge $KernelRaw $merged 2>&1 | Out-Null
    "kernel trace stopped: $merged ($([math]::Round((Get-Item $merged -ErrorAction SilentlyContinue).Length / 1MB, 1)) MB)"
}

switch ($Command) {
    'pilot' {
        Start-Trace 4096 'sequential'
        Start-Sleep -Seconds 60
        Stop-Trace
        "per minute: $([math]::Round((Get-Item $Etl).Length / 1MB, 1)) MB"
    }
    'start' {
        Start-Trace $MaxMB 'circular'
        if ($Xperf) { Start-Kernel }
    }
    'stop' { Stop-Trace }
    'watch' {
        # Start it after Harvesta, so the newest health log is this run's. A stream that opens and
        # never calls back (seen at the start of the pilot on 6 Nov) is kept as usb-open-N.etl and
        # the trace starts again; a stall in mid-set ends the watch. Each wait of 25 s covers the
        # DB2 reset (v0.4.0 waits 10 s, Windows then takes about 4 s) and the reopen.
        $log = Get-ChildItem (Get-HarvestaLogs) -Filter 'health-*.jsonl' | Sort-Object LastWriteTime | Select-Object -Last 1
        "watching $($log.Name) for a stall"
        # from its first line: a silent open comes in the first seconds
        $seen = 0
        $opens = 0
        $glitches = 0
        while ($true) {
            Start-Sleep -Seconds 2
            $lines = @(Get-Content $log.FullName)
            if ($lines.Count -le $seen) { continue }
            $new = $lines[$seen..($lines.Count - 1)]
            $seen = $lines.Count
            $glitch = $new | Where-Object { $_ -match '"event":"(slow_callback|callback_gap)"' } | Select-Object -First 1
            if ($Xperf -and $glitch -and $glitches -lt $Glitches) {
                # the kernel trace only: the USB trace keeps running for a stall
                $glitches++
                Start-Sleep -Seconds 5
                Stop-Kernel "kernel-glitch-$glitches.etl"
                Add-Content (Join-Path $Dir 'glitches.txt') "$glitches $glitch"
                "glitch $glitches kept as kernel-glitch-$glitches.etl: $glitch"
                Start-Kernel
            }
            $hit = $new | Where-Object { $_ -match '"event":"stream_gap"' -or ($_ -match '"event":"device_stalled"' -and $_ -match 'since it opened') } | Select-Object -First 1
            if (-not $hit) { continue }
            if ($FwVer -and $hit -match '"event":"stream_gap"') {
                # once, before Harvesta's reset: does the DB2's control endpoint still answer?
                # (never repeated: 5 failed requests latch the driver's hardware-failure flag)
                $out = Join-Path $Dir 'fwver-at-stall.txt'
                "$(Get-Date -Format o)" | Set-Content $out
                & (Join-Path $PSScriptRoot 'db2\db2-fwver.ps1') *>&1 | Out-String | Add-Content $out
                "db2-fwver at the stall: $out"
            }
            Start-Sleep -Seconds 25
            Stop-Trace
            if ($hit -match '"event":"stream_gap"') {
                Set-Content (Join-Path $Dir 'stall.txt') $hit
                "stall: $hit"
                break
            }
            $opens++
            Move-Item $Etl (Join-Path $Dir "usb-open-$opens.etl") -Force
            Add-Content (Join-Path $Dir 'opens.txt') $hit
            "silent open $opens kept as usb-open-$opens.etl: $hit"
            Start-Trace $MaxMB 'circular'
            if ($Xperf) {
                Move-Item (Join-Path $Dir 'kernel.etl') (Join-Path $Dir "kernel-open-$opens.etl") -Force -ErrorAction SilentlyContinue
                Start-Kernel
            }
            $seen = @(Get-Content $log.FullName).Count
        }
    }
    'report' {
        $csv = Join-Path $Dir 'usb.csv'
        tracerpt $Etl -o $csv -of CSV -y | Out-Null
        "written: $csv ($([math]::Round((Get-Item $csv).Length / 1MB, 1)) MB)"
        if (Test-Path (Join-Path $Dir 'stall.txt')) { "stall: $(Get-Content (Join-Path $Dir 'stall.txt'))" }
    }
}

<#
.SYNOPSIS
  Candidate gate (HV-215): reads the efficiency budgets that are CPU, frame, memory, count and time figures on a running
  build, once per candidate, on an UNLOADED mini PC: medians of three 20 s windows. Counts and sizes that cannot flake are
  suite tests (app/src/budgets.rs); this script is for the figures a loaded machine would change, so it is never part of
  `cargo test`.

  Budgets: planning ROADMAP, 25 Nov 2026 (commit 4ca7a74); the user may change any number (edit $Budget below).

.EXAMPLE
  powershell -NoProfile -File tools\candidate-gate.ps1 -Exe C:\HvCapture\int53\harvesta.exe -Song 'C:\Music\a.mp3'
  powershell -NoProfile -File tools\candidate-gate.ps1 -Exe ... -Song ... -DryRun        # one short window, to check the script only
  powershell -NoProfile -File tools\candidate-gate.ps1 -Exe ... -Song ... -Stems 'C:\Music\five-minute.mp3'   # adds the separation child (heavy: several minutes of CPU)

  Rules: nothing else running (stop decks, builds, other apps first); never on the Yoga unless the user says so; exit code 1 if any budget fails.
#>
param(
  [Parameter(Mandatory)][string]$Exe,
  [Parameter(Mandatory)][string]$Song,
  [string]$Stems = '',
  # an isolated data folder (HARVESTA_DATA_DIR): the run never touches the real settings or logs
  [string]$Data = '',
  # information only: a data folder whose saved output device is ABSENT (no audio stream opens), measured as one extra still row
  [string]$NoStreamData = '',
  # windows of 20 s per state: the CPU rows are the median of this many (Strategy, 25 Nov: 5)
  [int]$Windows = 5,
  # launches for the first-frame row: launch 1 is reported on its own (a cold file cache, Defender or the GPU make it slower), the budget is the MEDIAN of launches 2..N
  [int]$FirstFrameLaunches = 6,
  [switch]$DryRun
)
$ErrorActionPreference = 'Continue'
$Budget = @{
  # Strategy, 25 Nov (after the int.58 measurements): the gate measures WITH an audio stream open (the machine's default device)
  StillCpu = 4.0; StillFps = 2.0; DeckCpu = 12.5; UiMsPerFrame = 4.0
  Threads = 25; Handles = 600; WorkingSetMB = 260; BusiestIdleThread = 3.5
  StemsPeakGB = 2.0; HealthMBperHour = 2.0; FirstFrameMs = 900; FirstFrameLaunches = 6
}
$windows = if ($DryRun) { 1 } else { $Windows }
$secs = if ($DryRun) { 6 } else { 20 }
$warm = if ($DryRun) { 10 } else { 25 }
if ($Data) { New-Item -ItemType Directory -Force $Data | Out-Null; $env:HARVESTA_DATA_DIR = $Data; $env:HARVESTA_NOTE_DIR = Join-Path $Data 'notes' }
$logDir = if ($Data) { Join-Path $Data 'Harvesta\logs' } else { Join-Path $env:APPDATA 'Harvesta\logs' }
# a harvesta that is not ours is never stopped and never measured around: refuse
$foreign = @(Get-Process harvesta -ErrorAction SilentlyContinue)
if ($foreign.Count) { "REFUSED: harvesta already running (pid $($foreign.Id -join ',')), not ours"; exit 3 }
$results = New-Object System.Collections.Generic.List[object]
function Add-Result($name, $value, $limit, $unit, [bool]$ok) { $results.Add([pscustomobject]@{ Budget = $name; Measured = $value; Limit = "$limit $unit"; Verdict = $(if ($ok) { 'PASS' } else { 'FAIL' }) }) }
function Skip-Result($name, $why) { $results.Add([pscustomobject]@{ Budget = $name; Measured = '-'; Limit = '-'; Verdict = "SKIP ($why)" }) }
# CPU read from CYCLE TIME (QueryProcessCycleTime / QueryThreadCycleTime), as a share of one core at the processor's nominal clock; the old
# reading (process and thread times, GetProcessTimes) is kept beside it for one candidate to compare (the old one was bimodal by 3 points).
Add-Type -Namespace G -Name K -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern bool QueryProcessCycleTime(System.IntPtr h, out ulong c);
[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern bool QueryThreadCycleTime(System.IntPtr h, out ulong c);
[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern System.IntPtr OpenThread(uint access, bool inherit, uint tid);
[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern bool CloseHandle(System.IntPtr h);
'@
$baseMHz = [double](Get-CimInstance Win32_Processor | Select-Object -First 1).MaxClockSpeed
function Get-ThreadCycles($p) {
  $h = @{}
  foreach ($t in $p.Threads) {
    $th = [G.K]::OpenThread(0x0800, $false, [uint32]$t.Id)
    if ($th -ne [System.IntPtr]::Zero) { [uint64]$c = 0; if ([G.K]::QueryThreadCycleTime($th, [ref]$c)) { $h[$t.Id] = [double]$c }; [void][G.K]::CloseHandle($th) }
  }
  $h
}
function Get-AllCpu() { $h = @{}; foreach ($q in Get-Process -ErrorAction SilentlyContinue) { try { $h[$q.Id] = @($q.ProcessName, $q.TotalProcessorTime.TotalSeconds) } catch {} }; $h }
function Median($a) { $s = @($a | Sort-Object); $s[[int][math]::Floor(($s.Count - 1) / 2)] }

# one run of the app in a state; returns the numbers
function Measure-Run([string]$State, [string]$DataDir = '') {
  if ($DataDir) { $env:HARVESTA_DATA_DIR = $DataDir; $logDir = Join-Path $DataDir 'Harvesta\logs' } else { $logDir = $script:logDir }
  $before = (Get-ChildItem $logDir -ErrorAction SilentlyContinue).Name
  $args2 = @('--main')
  if ($State -eq 'deck') {
    $script = Join-Path $env:TEMP 'candidate-gate-play.txt'
    Set-Content -Path $script -Value 't=0 play A' -Encoding ascii
    $args2 = @('--soak', '3', '--load', "A=`"$Song`"", '--script', $script)
  }
  $p = Start-Process $Exe -ArgumentList $args2 -PassThru
  Start-Sleep $warm
  $p.Refresh()
  $start = [pscustomobject]@{ Threads = $p.Threads.Count; Handles = $p.HandleCount; WsMB = [math]::Round($p.WorkingSet64 / 1MB) }
  $cpu = @(); $top = @(); $cyc = @(); $topc = @(); $discarded = New-Object System.Collections.Generic.List[string]
  $logNow = { Get-ChildItem $logDir | Where-Object { $before -notcontains $_.Name } | Sort-Object LastWriteTime -Descending | Select-Object -First 1 }
  # a file still being written reports a stale size in the directory listing: open it to read the true length
  $trueLen = { $f = & $logNow; if (-not $f) { return 0 }; $fs = [System.IO.File]::Open($f.FullName, 'Open', 'Read', 'ReadWrite'); try { $fs.Length } finally { $fs.Dispose() } }
  $b0 = & $trueLen; $tb0 = Get-Date
  for ($k = 0; $k -lt $windows; $k++) {
    for ($attempt = 1; $attempt -le 4; $attempt++) {
      $p.Refresh(); $c0 = $p.TotalProcessorTime.TotalSeconds; $t0 = Get-Date
      $a = @{}; foreach ($t in $p.Threads) { $a[$t.Id] = $t.TotalProcessorTime.TotalSeconds }
      $ta = Get-ThreadCycles $p; [uint64]$pc0 = 0; [void][G.K]::QueryProcessCycleTime($p.Handle, [ref]$pc0)
      $o0 = Get-AllCpu
      Start-Sleep $secs
      $p.Refresh(); $dt = ((Get-Date) - $t0).TotalSeconds
      [uint64]$pc1 = 0; [void][G.K]::QueryProcessCycleTime($p.Handle, [ref]$pc1); $tb = Get-ThreadCycles $p
      $o1 = Get-AllCpu
      # an outside process over 50 % of a core in the window: the window is thrown away and repeated, and the gate says what it was
      $worst = $null; $worstPct = 0.0
      foreach ($id in $o1.Keys) {
        if ($id -eq $p.Id -or $id -eq $PID -or -not $o0.ContainsKey($id)) { continue }
        $d = ($o1[$id][1] - $o0[$id][1]) / $dt * 100
        if ($d -gt $worstPct) { $worstPct = $d; $worst = $o1[$id][0] }
      }
      if ($worstPct -gt 50 -and $attempt -lt 4) { $discarded.Add("window $($k + 1): $worst used $([math]::Round($worstPct)) % of a core, repeated"); continue }
      if ($worstPct -gt 50) { $discarded.Add("window $($k + 1): $worst used $([math]::Round($worstPct)) % of a core on the 4th try: kept, TAINTED") }
      $cpu += ($p.TotalProcessorTime.TotalSeconds - $c0) / $dt * 100
      $best = 0.0
      foreach ($t in $p.Threads) { $d = ($t.TotalProcessorTime.TotalSeconds - $(if ($a.ContainsKey($t.Id)) { $a[$t.Id] } else { 0 })) / $dt * 100; if ($d -gt $best) { $best = $d } }
      $top += $best
      $cyc += ([double]($pc1 - $pc0)) / $dt / ($baseMHz * 1e6) * 100
      $bc = 0.0
      foreach ($id in $tb.Keys) { $d = ($tb[$id] - $(if ($ta.ContainsKey($id)) { $ta[$id] } else { $tb[$id] })) / $dt / ($baseMHz * 1e6) * 100; if ($d -gt $bc) { $bc = $d } }
      $topc += $bc
      break
    }
  }
  $b1 = & $trueLen; $span = ((Get-Date) - $tb0).TotalSeconds
  $log = Get-ChildItem $logDir | Where-Object { $before -notcontains $_.Name } | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  $text = if ($log) { Get-Content $log.FullName } else { @() }
  $fps = @($text | Where-Object { $_ -match '"event":"ui_fps"' } | ForEach-Object { if ($_ -match '"detail":"([0-9.]+) fps') { [double]$Matches[1] } })
  $ff = $null
  foreach ($l in $text) { if ($l -match 'first frame after (\d+) ms') { $ff = [int]$Matches[1]; break } }
  # callbacks a second over the measured span, from the health log's status lines: a stream that is open but silent proves nothing
  $cbRows = @($text | Where-Object { $_ -match '"uptime_s"' })
  $cbPerSec = $null
  if ($cbRows.Count -gt 40) {
    $first = $cbRows[$cbRows.Count - 41]; $last = $cbRows[-1]
    if ($first -match '"uptime_s":(\d+),"callbacks":(\d+)') { $u0 = [double]$Matches[1]; $c0 = [double]$Matches[2] }
    if ($last -match '"uptime_s":(\d+),"callbacks":(\d+)') { $u1 = [double]$Matches[1]; $c1 = [double]$Matches[2] }
    if ($u1 -gt $u0) { $cbPerSec = [math]::Round(($c1 - $c0) / ($u1 - $u0), 1) }
  }
  $device = $null
  foreach ($l in $text) { if ($l -match '"event":"device_opened","detail":"([^"]+)') { $device = $Matches[1]; break } }
  Stop-Process -Id $p.Id -ErrorAction SilentlyContinue
  Start-Sleep 3
  if ($DataDir) { if ($Data) { $env:HARVESTA_DATA_DIR = $Data } else { Remove-Item Env:HARVESTA_DATA_DIR -ErrorAction SilentlyContinue } }
  [pscustomobject]@{ Discarded = $discarded; CpuOld = [math]::Round((Median $cpu), 1); TopOld = [math]::Round((Median $top), 1); CpuSpread = "$([math]::Round(($cyc | Measure-Object -Minimum).Minimum, 1))-$([math]::Round(($cyc | Measure-Object -Maximum).Maximum, 1))"; CbPerSec = $cbPerSec; Device = $device; Cpu = [math]::Round((Median $cyc), 1); Top = [math]::Round((Median $topc), 1); Fps = $(if ($fps.Count -ge 2) { [math]::Round((Median ($fps | Select-Object -Skip 1)), 1) } else { $null }); Start = $start; FirstFrame = $ff; HealthMBh = [math]::Round(($b1 - $b0) / [math]::Max($span, 1) * 3600 / 1MB, 2) }
}

# first frame: N plain launches of the app, each stopped as soon as its start-up line is in the health log (about 6-10 s each)
function Measure-FirstFrames([int]$N) {
  $ld = $script:logDir
  $vals = @()
  for ($i = 1; $i -le $N; $i++) {
    $before = (Get-ChildItem $ld -ErrorAction SilentlyContinue).Name
    $p = Start-Process $Exe -ArgumentList @('--main') -PassThru
    $ff = $null
    for ($w = 0; $w -lt 60 -and $null -eq $ff; $w++) {
      Start-Sleep -Milliseconds 500
      $log = Get-ChildItem $ld -ErrorAction SilentlyContinue | Where-Object { $before -notcontains $_.Name } | Sort-Object LastWriteTime -Descending | Select-Object -First 1
      if ($log) { foreach ($l in (Get-Content $log.FullName -ErrorAction SilentlyContinue)) { if ($l -match 'first frame after (\d+) ms') { $ff = [int]$Matches[1]; break } } }
    }
    Stop-Process -Id $p.Id -ErrorAction SilentlyContinue
    Start-Sleep 3
    $vals += $ff
  }
  $vals
}
$sha = (Get-FileHash $Exe -Algorithm SHA256).Hash.ToLower()
"candidate: $Exe  sha256 $sha  ($(if ($DryRun) { 'DRY RUN: 1 short window, figures not valid' } else { "medians of $Windows x 20 s; CPU = CYCLE TIME at the nominal clock ($baseMHz MHz), not a Task Manager percentage" }))"
$still = Measure-Run 'still'
$deck = Measure-Run 'deck'
$ffLaunches = if ($DryRun) { @() } else { @(Measure-FirstFrames $FirstFrameLaunches) }
$none = if ($NoStreamData) { Measure-Run 'still' $NoStreamData } else { $null }

if ($still.Device) { "audio device (stream open): $($still.Device)" } else { Add-Result 'an audio stream is open' 'none' 'one' 'stream' $false }
if ($null -eq $still.CbPerSec) { Skip-Result 'audio callback running (callbacks a second)' 'run too short to read' } else { Add-Result 'audio callback running (callbacks a second)' $still.CbPerSec 50 'or more' ($still.CbPerSec -ge 50) }
Add-Result 'still screen CPU (one core, cycle time at nominal MHz)' "$($still.Cpu) %" $Budget.StillCpu '%' ($still.Cpu -le $Budget.StillCpu)
if ($null -ne $still.Fps) { Add-Result 'still screen frames a second' $still.Fps $Budget.StillFps 'fps' ($still.Fps -le $Budget.StillFps) } else { Skip-Result 'still screen frames a second' 'no ui_fps line yet: run longer' }
Add-Result 'one deck playing, CPU (window behind; cycle time at nominal MHz)' "$($deck.Cpu) %" $Budget.DeckCpu '%' ($deck.Cpu -le $Budget.DeckCpu)
if ($null -ne $deck.Fps -and $deck.Fps -gt 0) {
  $ms = [math]::Round($deck.Top / 100 * 1000 / $deck.Fps, 2)
  Add-Result 'UI-thread CPU per frame (busiest thread, deck playing)' "$ms ms" $Budget.UiMsPerFrame 'ms' ($ms -le $Budget.UiMsPerFrame)
} else { Skip-Result 'UI-thread CPU per frame' 'no fps' }
Add-Result 'threads at start' $still.Start.Threads $Budget.Threads 'threads' ($still.Start.Threads -le $Budget.Threads)
Add-Result 'handles at start' $still.Start.Handles $Budget.Handles 'handles' ($still.Start.Handles -le $Budget.Handles)
Add-Result 'working set at start, nothing loaded' "$($still.Start.WsMB) MB" $Budget.WorkingSetMB 'MB' ($still.Start.WsMB -le $Budget.WorkingSetMB)
Add-Result 'busiest thread, still screen' "$($still.Top) %" $Budget.BusiestIdleThread '%' ($still.Top -le $Budget.BusiestIdleThread)
if ($ffLaunches.Count -ge 3 -and -not ($ffLaunches | Where-Object { $null -eq $_ })) {
  $rest = @($ffLaunches | Select-Object -Skip 1)
  $med = Median $rest
  Add-Result "start to first frame (median of launches 2-$($ffLaunches.Count))" "$med ms" $Budget.FirstFrameMs 'ms' ($med -le $Budget.FirstFrameMs)
  $results.Add([pscustomobject]@{ Budget = 'INFO: first frame, launch 1 on its own (cold start)'; Measured = "$($ffLaunches[0]) ms"; Limit = '-'; Verdict = 'info' })
  $results.Add([pscustomobject]@{ Budget = 'INFO: first frame, every launch'; Measured = ($ffLaunches -join ', ') + ' ms'; Limit = '-'; Verdict = 'info' })
} else { Skip-Result 'start to first frame' "needs $FirstFrameLaunches launches (dry run or a launch gave no start-up line)" }
$results.Add([pscustomobject]@{ Budget = 'INFO: first frame in the still / deck runs (single launches)'; Measured = "$($still.FirstFrame) / $($deck.FirstFrame) ms"; Limit = '-'; Verdict = 'info' })
Add-Result 'health log per hour' "$($still.HealthMBh) MB" $Budget.HealthMBperHour 'MB' ($still.HealthMBh -le $Budget.HealthMBperHour)

if ($Stems) {
  if ($DryRun) { Skip-Result 'stems separation child peak' 'dry run: the heavy run is skipped' }
  else {
    $models = Join-Path $env:APPDATA 'Harvesta\models'; $store = Join-Path $env:TEMP 'candidate-gate-stems'
    New-Item -ItemType Directory -Force $store | Out-Null
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe; $psi.Arguments = "--separate `"$Stems`" standard `"$models`" `"$store`""
    $psi.UseShellExecute = $false; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardInput = $true
    $c = [System.Diagnostics.Process]::Start($psi); $null = $c.StandardOutput.ReadToEndAsync()
    $peak = 0.0
    while (-not $c.HasExited) { try { $c.Refresh(); $peak = [math]::Max($peak, [double]$c.PeakWorkingSet64) } catch {}; Start-Sleep -Milliseconds 500 }
    $gb = [math]::Round($peak / 1GB, 2)
    Add-Result 'stems separation child peak (5-minute song)' "$gb GB" $Budget.StemsPeakGB 'GB' ($gb -le $Budget.StemsPeakGB)
  }
} else { Skip-Result 'stems separation child peak' 'pass -Stems <5-minute song> for the heavy run' }

foreach ($pair in @(@('still', $still), @('deck', $deck))) { $r = $pair[1]; $results.Add([pscustomobject]@{ Budget = "INFO: $($pair[0]) CPU by the old reading (process times), median of $windows"; Measured = "$($r.CpuOld) % CPU, busiest thread $($r.TopOld) %; cycle-time spread $($r.CpuSpread) %"; Limit = '-'; Verdict = 'info' }); foreach ($dmsg in $r.Discarded) { $results.Add([pscustomobject]@{ Budget = "INFO: $($pair[0]) $dmsg"; Measured = '-'; Limit = '-'; Verdict = 'info' }) } }
if ($none) { $results.Add([pscustomobject]@{ Budget = 'INFO: still screen, no stream open (not a budget)'; Measured = "$($none.Cpu) % CPU, busiest thread $($none.Top) %"; Limit = '-'; Verdict = 'info' }) }
$results | Format-Table -AutoSize | Out-String | Write-Host
$failed = @($results | Where-Object { $_.Verdict -eq 'FAIL' }).Count
if ($DryRun) { 'DRY RUN done: the table shows the script works, not that the build passes.' }
elseif ($failed) { "GATE: $failed budget(s) FAILED" } else { 'GATE: all measured budgets pass' }
if ($failed -and -not $DryRun) { exit 1 }

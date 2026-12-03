# hvmon.ps1 v4 (27 Nov; v3 of 25 Nov below): ONE Yoga helper, light by design. Windows PowerShell 5.1.
# Rules: counters are created ONCE at start. No all-process scan: the program list comes from ONE persistent category read (no Get-Counter, v6) of Process\% Processor Time every 10 s (not in the first 10 s); the GPU counter only from 30 s on, every 30 s.
# The watcher is started at least 60 s BEFORE the app: the gate reads the temperature only after -SettleSec (60) s of its own life, so its start burst has passed.
# Rows (1 s for -FastSec 60 s after the app starts, then every 3 s): time, elapsed_s, tempC, zone, state, harvesta_cpu_pct (app by PID), total CPU %, privileged %, DPC %, interrupt %, performance %, frequency MHz, top5, gpu.
#   start only from <= StartMax C with no app (COOL.txt: "OK n C" or "NOT COOLED n C"; an empty or failed read = NOT COOLED), first -IgnoreSec (90) s after the app starts are logged but never acted on,
#   plain close (CloseMainWindow) when the zone has been at or above CloseAt (93) for CloseHoldSec (10) s in a row (user rule 25 Nov; was one reading), hard stop (Stop-Process of the owned PID) when it has been at or above HardAt (96) for HardHoldSec (3) s in a row (was instant). A shorter spike never closes anything.
# SAFETY (standing rule 25 Nov): the app watched/closed/stopped is the one whose PID is in -PidFile (written by launch-own.ps1); never found by name, title or path. Nothing of Lenovo, Defender or Windows is touched.
# At start it writes, read-only, the Lenovo / Defender / Search processes with their start times to events.txt, so a spike can be matched to a start.
# Replay mode for the mini PC: -ReplayFile temps.csv (time,tempC,state): decisions are only written. Output (in -Out): samp.csv, events.txt, COOL.txt
# v4 RULES (27 Nov, after the 26 Nov banner run: -NoApp mode had no pid to act on, the stop rules were blind for six launches, the 90 s ignore window also covered the hard stop):
#  A. THE HARD STOP (zone >= HardAt for HardHoldSec in a row) APPLIES FROM THE FIRST SECOND, in every mode and every phase, also inside the first IgnoreSec seconds. Only the PLAIN CLOSE (>= CloseAt for CloseHoldSec) keeps the start-up window IgnoreSec in single-app mode (a start-up burst may touch 93 C for a few seconds); in multi-pid mode (-PidsFile) both apply from the first second.
#  B. MULTI-PID MODE: -PidsFile <file> (one pid per line, appended by whoever launches; own pids only). hvmon re-reads it every second and acts on every LIVE pid in it whose process name is -ProcName (default harvesta_pro). It keeps watching after a stop (it does not exit) so later launches stay guarded. Also acts in -NoApp mode (-NoApp just means "no single app to wait for").
#  C. FAIL CLOSED: if no valid zone value (empty, not a number, or the sensor read fails) for more than 5 s while owned pids are alive: event 'NO VALID ZONE ... FAIL CLOSED' and a HARD STOP of the owned pids. At the start the gate says NOT COOLED for an empty read (as before).
#  D. -FakeZoneFile <file> (TEST ONLY): the zone comes from the last line of that file instead of the counters (empty/non-numeric = no valid zone). Used by the dry check hvmon-dry-check.ps1 with dummy processes (never Harvesta).
#  E. The zone is read ONLY from the Thermal Zone Information counters here (never WMI MSAcpi, which returned -1 in the user's session); every other script reads it from this samp.csv (newest row, must be < 5 s old).
param([string]$Out = 'C:\HvTest\heat9', [int]$StartMax = 58, [int]$CloseAt = 93, [int]$HardAt = 96, [int]$IgnoreSec = 90,
      [int]$CoolMaxMin = 30, [string]$ReplayFile = '', [string]$StopFile = 'SAMP-STOP', [int]$FastSec = 60, [int]$CloseHoldSec = 10, [int]$HardHoldSec = 3, [int]$SettleSec = 60,
      [string]$PidFile = 'C:\HvTest\int54\owned.pid', [switch]$NoApp, [int]$NoAppSeconds = 900, [string]$ProcName = 'harvesta_pro', [string]$PidsFile = '', [string]$FakeZoneFile = '', [int]$MaxRunSec = 0, [int]$CapGraceSec = 15)
# v5 (27 Nov, Yoga kit fix): -MaxRunSec N (0 = off; the kit runners always pass it) is a HARD TIME CAP in EVERY mode (single app, multi-pid, -NoApp): N seconds after the app started (single app) or after hvmon's loop started (multi-pid, -NoApp), hvmon logs 'TIME CAP', asks every owned pid to close, waits -CapGraceSec (15) s, hard-stops what is left (own pids only) and EXITS. -ProcName now also names the single app (default harvesta_pro; the dry check uses a dummy name).
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Out | Out-Null
$csv = Join-Path $Out 'samp.csv'; $ev = Join-Path $Out 'events.txt'; $cool = Join-Path $Out 'COOL.txt'; $stop = Join-Path $Out $StopFile
Remove-Item $csv, $ev, $cool, $stop -ErrorAction SilentlyContinue
$replay = $ReplayFile -ne ''
if ($replay) { $rows = @(Import-Csv $ReplayFile); $ri = 0 }
function E($m) { ('{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m) | Add-Content $ev }
$ncpu = [Environment]::ProcessorCount
$myStart = Get-Date
# ---- counters, created once
$tzc = @(); try { $cat = New-Object System.Diagnostics.PerformanceCounterCategory('Thermal Zone Information'); foreach ($i in $cat.GetInstanceNames()) { $c = New-Object System.Diagnostics.PerformanceCounter('Thermal Zone Information', 'Temperature', $i, $true); [void]$c.NextValue(); $tzc += $c } } catch {}
function PC($cat, $name, $inst) { try { $c = New-Object System.Diagnostics.PerformanceCounter($cat, $name, $inst, $true); [void]$c.NextValue(); return $c } catch { return $null } }
$cTot = PC 'Processor' '% Processor Time' '_Total'; $cPriv = PC 'Processor' '% Privileged Time' '_Total'; $cDpc = PC 'Processor' '% DPC Time' '_Total'; $cInt = PC 'Processor' '% Interrupt Time' '_Total'
$cPerf = PC 'Processor Information' '% Processor Performance' '_Total'; $cFreq = PC 'Processor Information' 'Processor Frequency' '_Total'
function CtrVal($c) { if ($c) { try { return [math]::Round($c.NextValue(), 1) } catch { return '' } } else { return '' } }
$script:zone = ''
function Temp() {
  if ($FakeZoneFile) { try { $fz = [string](Get-Content $FakeZoneFile -ErrorAction Stop | Select-Object -Last 1); $d = 0.0; if ([double]::TryParse($fz.Trim(), [ref]$d) -and $d -gt 0) { $script:zone = 'fake'; return [int][math]::Round($d) } else { return $null } } catch { return $null } }
  if ($replay) { if ($script:ri -lt $rows.Count) { $r = $rows[$script:ri]; $script:ri++; $script:rstate = $r.state; return [int]$r.tempC } else { return $null } }
  try { $best = $null; $bv = 0; foreach ($c in $tzc) { $v = $c.NextValue(); if ($v -gt $bv) { $bv = $v; $best = $c.InstanceName } }; if ($bv -gt 0) { $script:zone = $best; return [int][math]::Round($bv - 273.15) } else { return $null } } catch { return $null }
}
# v6 (27 Nov, HV-240): NO Get-Counter. ONE persistent PerformanceCounterCategory object per category (created once); each call reads the category once (ReadCategory) and computes cooked values against the previous raw samples. Get-Counter per call re-resolves the counter paths and heated the idle Yoga.
$script:catObj = @{}; $script:catPrev = @{}
function CatCooked($cat, $ctr) {   # -> hashtable instance -> cooked value (first call only primes: returns an empty table)
  $out = @{}
  try {
    if (-not $script:catObj.ContainsKey($cat)) { $script:catObj[$cat] = New-Object System.Diagnostics.PerformanceCounterCategory($cat) }
    $col = $script:catObj[$cat].ReadCategory()[$ctr]; $cur = @{}
    foreach ($k in $col.Keys) { $cur[$k] = $col[$k].Sample }
    $pk = "$cat|$ctr"
    if ($script:catPrev.ContainsKey($pk)) { foreach ($k in $cur.Keys) { if ($script:catPrev[$pk].ContainsKey($k)) { try { $out[$k] = [System.Diagnostics.CounterSampleCalculator]::ComputeCounterValue($script:catPrev[$pk][$k], $cur[$k]) } catch { } } } }
    $script:catPrev[$pk] = $cur
  } catch { }
  return $out
}
function Top5() {
  try { $h = CatCooked 'Process' '% Processor Time'; if (-not $h.Count) { return '' }
        $s = $h.GetEnumerator() | Where-Object { $_.Key -notmatch '^(_total|idle)$' } | Sort-Object Value -Descending | Select-Object -First 5
        return (($s | ForEach-Object { '{0}={1:N1}' -f $_.Key, ($_.Value / $ncpu) }) -join ';') } catch { return '' }
}
function Gpu() { try { $h = CatCooked 'GPU Engine' 'Utilization Percentage'; if (-not $h.Count) { return '' }; return [math]::Round(($h.Values | Measure-Object -Sum).Sum, 1) } catch { return '' } }
'time,elapsed_s,tempC,zone,state,harvesta_cpu_pct,total_cpu_pct,privileged_pct,dpc_pct,interrupt_pct,performance_pct,freq_mhz,top5_cpu_pct,gpu_sum_pct' | Set-Content $csv
$plan = ''; try { $plan = (powercfg /getactivescheme) -replace '\s+', ' ' } catch {}
E ('hvmon v3 start; StartMax {0}, CloseAt {1}, HardAt {2}, ignore first {3} s, settle {4} s; replay={5}; power plan: {6}' -f $StartMax, $CloseAt, $HardAt, $IgnoreSec, $SettleSec, $replay, $plan)
E ('temperature sensors: ' + $(if ($replay) { 'replay file' } else { (($tzc | ForEach-Object { '{0}={1}C' -f $_.InstanceName, [math]::Round($_.NextValue() - 273.15) }) -join '; ') }) + ' (hottest zone used; on the mini PC this is NOT a CPU temperature: report no valid CPU temperature sensor there)')
try { $lp = Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -match 'Lenovo|Vantage|MsMpEng|MpDefender|TiWorker|TrustedInstaller|SearchIndexer|LSB' } | ForEach-Object { '{0} pid {1} started {2}' -f $_.ProcessName, $_.Id, $(try { $_.StartTime.ToString('HH:mm:ss') } catch { '?' }) }; E ('Lenovo/Defender/Windows processes at start: ' + ($lp -join ' | ')) } catch {}
# ---- 1. settle, then the cool-down gate (an empty or failed read is NOT COOLED)
if (-not $replay) { while ((((Get-Date) - $myStart).TotalSeconds -lt $SettleSec) -and -not (Test-Path $stop)) { Start-Sleep 2 } }
$t0 = Get-Date; $t = Temp
while ($t -ne $null -and $t -gt $StartMax -and (((Get-Date) - $t0).TotalMinutes -lt $CoolMaxMin) -and -not $replay -and -not (Test-Path $stop)) { Start-Sleep 5; $t = Temp }
if ($replay) { $lastCool = $t; while ($t -ne $null -and $script:rstate -eq 'cooling') { $lastCool = $t; $t = Temp }; $startT = $lastCool; $script:ri-- }
if ($replay) { "REPLAY start temp $startT C" | Set-Content $cool; E "replay: start temp $startT C" }
elseif ($t -ne $null -and $t -le $StartMax) { "OK $t C" | Set-Content $cool; E "cool: $t C (start limit $StartMax)" } else { "NOT COOLED $t C" | Set-Content $cool; E "NOT COOLED '$t' C"; if (-not $NoApp) { exit 1 } }
# ---- 2. the app, by PID from the pid file (or -NoApp: just watch for -NoAppSeconds)
$app = $null; $appStart = Get-Date
if ($replay) { E 'replay: app considered started now' }
elseif ($NoApp) { E ('no-app watch for {0} s' -f $NoAppSeconds) }
else { $aw0 = Get-Date; while (-not $app -and -not (Test-Path $stop) -and -not ($MaxRunSec -gt 0 -and (((Get-Date) - $aw0).TotalSeconds -gt 900))) { Start-Sleep 1; if (Test-Path $PidFile) { $oid = [int](Get-Content $PidFile | Select-Object -First 1); $app = Get-Process -Id $oid -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -eq $ProcName } } }
       if ($app) { $appStart = $app.StartTime; E ('app started at {0}, pid {1}' -f $appStart.ToString('HH:mm:ss'), $app.Id) } }
if (-not $replay -and -not $NoApp -and -not $app -and -not (Test-Path $stop) -and $PidsFile -eq '') { E 'v5: no app appeared within 900 s: hvmon exits (nothing was watched)'; exit 2 }
$multi = ($PidsFile -ne '')
function Owned() {   # live processes whose pid is listed in $PidsFile (own pids only) and whose name is $ProcName
  $r = @(); if (-not $multi -or -not (Test-Path $PidsFile)) { return $r }
  foreach ($l in (Get-Content $PidsFile -ErrorAction SilentlyContinue)) { $x = 0; if ([int]::TryParse(([string]$l).Trim(), [ref]$x)) { $pp = Get-Process -Id $x -ErrorAction SilentlyContinue; if ($pp -and $pp.ProcessName -eq $ProcName) { $r += $pp } } }
  return $r
}
$badSince = $null; $failDone = $false; $hardDone = $false; $capBase = if ($app) { $appStart } else { Get-Date }
# ---- 3. sampling loop
$hotSince = $null; $hardSince = $null; $n = 0; $closed = $false; $closedAt = $null; $prevCpu = $null; $top = ''; $peak = 0; $lastTop = Get-Date; $lastGpu = Get-Date
while (-not (Test-Path $stop)) {
  $n++; $ts = Get-Date
  if ($MaxRunSec -gt 0 -and -not $replay -and (($ts - $capBase).TotalSeconds -ge $MaxRunSec)) {   # v5 HARD TIME CAP: checked first in every pass, whatever the zone reads
    $tg = @(); if ($multi) { $tg = @(Owned) } elseif ($app -and -not $app.HasExited) { $tg = @($app) }
    E ('TIME CAP {0} s reached: plain close of own pid(s) {1}, hard stop after {2} s if still alive, then hvmon exits' -f $MaxRunSec, $(if ($tg.Count) { ($tg | ForEach-Object { $_.Id }) -join ',' } else { '(none alive)' }), $CapGraceSec)
    foreach ($q in $tg) { [void]$q.CloseMainWindow() }
    $until = (Get-Date).AddSeconds($CapGraceSec); while ((Get-Date) -lt $until -and (@($tg | Where-Object { $_.Refresh(); -not $_.HasExited }).Count)) { Start-Sleep -Milliseconds 500 }
    foreach ($q in $tg) { $q.Refresh(); if (-not $q.HasExited) { E ('TIME CAP: pid {0} did not close in {1} s: HARD STOP' -f $q.Id, $CapGraceSec); Stop-Process -Id $q.Id -Force -ErrorAction SilentlyContinue } }
    break
  }
  $t = Temp
  if ($t -eq $null) {
    if ($replay) { E 'replay ended'; break }
    if (-not $badSince) { $badSince = Get-Date }
    if ((((Get-Date) - $badSince).TotalSeconds -gt 5) -and -not $failDone) {
      $tg = @(); if ($multi) { $tg = Owned } elseif ($app -and -not $app.HasExited) { $tg = @($app) }
      if ($tg.Count) { $failDone = $true; E ('NO VALID ZONE for more than 5 s: FAIL CLOSED, hard stop of pid {0}' -f (($tg | ForEach-Object { $_.Id }) -join ',')); foreach ($q in $tg) { Stop-Process -Id $q.Id -Force -ErrorAction SilentlyContinue } }
    }
    Start-Sleep 1; continue
  }
  $badSince = $null; $failDone = $false
  if ($t -gt $peak) { $peak = $t }
  $age = if ($replay) { $n } else { ((Get-Date) - $appStart).TotalSeconds }
  if ($NoApp -and $age -ge $NoAppSeconds) { break }
  $state = if ($replay) { $script:rstate } elseif ($age -lt $IgnoreSec -and -not $NoApp -and -not $multi) { 'startup-ignored' } else { 'running' }
  if (-not $replay -and -not $NoApp -and -not $multi) { if ($app) { $app.Refresh() }; if ($app -and $app.HasExited) { E ('app exited (code {0}); peak {1} C' -f $app.ExitCode, $peak); break } }
  $hcpu = ''
  if (-not $replay -and $app) { $cpu = $app.TotalProcessorTime.TotalSeconds; $now = Get-Date; if ($prevCpu) { $hcpu = '{0:N1}' -f (100 * ($cpu - $prevCpu[0]) / (($now - $prevCpu[1]).TotalSeconds * $ncpu)) }; $prevCpu = @($cpu, $now) }
  $tp = ''; $gp = ''
  if (-not $replay) {
    if ($age -ge 10 -and (((Get-Date) - $lastTop).TotalSeconds -ge 10)) { $lastTop = Get-Date; $tp = Top5 }
    if ($age -ge 30 -and (((Get-Date) - $lastGpu).TotalSeconds -ge 30)) { $lastGpu = Get-Date; $gp = Gpu }
  }
  $line = '{0},{1:N0},{2},{3},{4},{5},{6},{7},{8},{9},{10},{11},"{12}",{13}' -f (Get-Date -Format 'HH:mm:ss'), $age, $t, $script:zone, $state, $hcpu, $(CtrVal $cTot), $(CtrVal $cPriv), $(CtrVal $cDpc), $(CtrVal $cInt), $(CtrVal $cPerf), $(CtrVal $cFreq), $tp, $gp
  if ($replay) { $line = '{0},{1:N0},{2},replay,{3},,,,,,,,"",' -f $rows[$script:ri - 1].time, $age, $t, $state }
  Add-Content $csv $line
  $clk = if ($replay) { [datetime]::ParseExact(([string]$rows[$script:ri - 1].time), 'HH:mm:ss', $null) } else { Get-Date }
  if ($t -ge $CloseAt -and $state -eq 'running') { if (-not $hotSince) { $hotSince = $clk } } else { $hotSince = $null }
  if ($t -ge $HardAt) { if (-not $hardSince) { $hardSince = $clk } } else { $hardSince = $null }
  if ($multi -and $hardSince -and -not $replay -and (($clk - $hardSince).TotalSeconds -ge ($HardHoldSec - 0.5)) -and -not $hardDone) {
    $tg = Owned; $hardDone = $true
    E ("{0} C for {1} s: HARD STOP of own pid(s) {2}" -f $t, $HardHoldSec, $(if ($tg.Count) { ($tg | ForEach-Object { $_.Id }) -join ',' } else { '(none alive)' })); foreach ($q in $tg) { Stop-Process -Id $q.Id -Force -ErrorAction SilentlyContinue }
  }
  if (-not $hardSince) { $hardDone = $false }
  if ($hardSince -and -not $multi -and (-not $NoApp) -and (($clk - $hardSince).TotalSeconds -ge ($HardHoldSec - 0.5))) {
    if ($replay) { E ("{0} C for {1} s: HARD STOP (replay: not sent)" -f $t, $HardHoldSec); break }
    if ($app -and -not $app.HasExited) { E ("{0} C for {1} s: HARD STOP of pid {2}" -f $t, $HardHoldSec, $app.Id); Stop-Process -Id $app.Id -Force }
    break
  }
  if ($multi -and $hotSince -and -not $replay -and -not $closed -and (($clk - $hotSince).TotalSeconds -ge ($CloseHoldSec - 0.5))) {
    $tg = Owned; $closed = $true
    E ("{0} C at or above {1} for {2} s: PLAIN CLOSE of own pid(s) {3}" -f $t, $CloseAt, $CloseHoldSec, $(if ($tg.Count) { ($tg | ForEach-Object { $_.Id }) -join ',' } else { '(none alive)' })); foreach ($q in $tg) { [void]$q.CloseMainWindow() }
  }
  if ($multi -and -not $hotSince) { $closed = $false }
  if ($hotSince -and -not $closed -and -not $NoApp -and -not $multi -and (($clk - $hotSince).TotalSeconds -ge ($CloseHoldSec - 0.5))) {
    $closed = $true; $closedAt = Get-Date
    E ("{0} C at or above {1} for {2} s after the start-up window: PLAIN CLOSE{3}" -f $t, $CloseAt, $CloseHoldSec, $(if ($replay) { ' (replay: not sent)' } else { '' }))
    if (-not $replay -and $app) { [void]$app.CloseMainWindow() }
    if ($replay) { break }
  }
  if ($NoApp -and -not $multi -and $t -ge 90 -and -not $closed) { E ('{0} C in the no-app watch (nothing of ours to close)' -f $t); $closed = $true }
  if (-not $replay) { $step = if ($NoApp -or $multi -or $age -lt $FastSec) { 1000 } else { 3000 }; $sl = $step - ((Get-Date) - $ts).TotalMilliseconds; if ($sl -gt 30) { Start-Sleep -Milliseconds ([int]$sl) } }
}
E ('hvmon end; peak {0} C' -f $peak)

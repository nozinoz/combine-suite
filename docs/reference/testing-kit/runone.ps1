# runone.ps1 (v2, 27 Nov 2026): ONE remote orchestrator = ONE ssh session per run (start it, read Base\runone-result.txt at the end). Windows PowerShell 5.1.
# v2 (Yoga kit fix, "1.1.1 first"): the three things the 26 Nov blind-guard day showed were missing.
#  (a) STOPS ARE ENFORCED IN THIS MODE: a HARD TIME CAP (-MaxRunSec, default DurationSec + 120, never above 1800 unless -UserWord names the user's word) and the HEAT CAPS (hvmon v5 does 93 C/10 s plain close and 96 C/3 s hard stop; this script is the SECOND guard: it reads hvmon's newest sample itself every 2 s and applies the same two rules, and it fails closed if hvmon dies or its samples go stale or invalid for more than 5 s). Whatever ends the run, the END PROOF runs: every process this run started (app and hvmon, recorded with pid AND start time) is checked by exact pid; a survivor gets a hard stop; the result file says CLEAN or NOT CLEAN.
#  (b) ONE CONNECTION, NO POLLING LOGINS: this is the only script to start; it never calls ssh, never starts a second remote session, and polls only local files and local pids. A lock (Base\kit.lock) refuses a second run while the first is alive (exit 12). The result file records the sshd count at the start and at the end, so a polling tester shows up.
#  (c) THE PRECONDITION LINE IS WRITTEN FIRST (line 1 of runone-result.txt, before the lock, the wait rule or anything else, also on a refusal): build from the exe's --build-info, flags, tracks, soak, DJ mode, priority class, stems, minutes since boot, caps. After the run a PRECONDITION-CHECK line reads the same facts from the app's own health log.
# Standing rules kept: nothing of Lenovo/Defender/Windows is stopped or changed; the app is only ever found by the PID launch-own wrote; never --help; no restart of the machine.
# Steps: precondition line; lock; WAIT RULE after a boot (>= 10 min since boot AND LenovoVantage-*.exe add-ins seen running >= 60 s, or >= 15 min if they never appear; after a resume from sleep -ResumeMinutes); hvmon (the only helper) at least 60 s before the app, its gate must say OK n C; launch-own; guarded wait; plain close, hard stop if it does not go; end proof; PRECONDITION-CHECK; result.
# Exit codes: 0 ran and clean, 5 not cooled / not started, 7 a guard stopped the app, 11 time cap stopped the app, 12 another run holds the lock, 13 NOT CLEAN at the end, 4/8/9 launch refusals (see launch-own).
# -ProcName / -FakeZoneFile / -SettleSec exist for the Mini PC dry check (runone-dry-check.ps1) only: a renamed copy of powershell.exe stands in for the app.
param([string]$Exe, [string]$Args2 = '--main', [string]$Data, [string]$Note, [string]$Base = 'C:\HvTest\int58', [string]$Kit = 'C:\HvTest\int58', [string]$Out = 'C:\HvTest\heat9',
      [int]$DurationSec = 120, [int]$MaxRunSec = 0, [string]$UserWord = '', [int]$StartMax = 58, [int]$ResumeMinutes = -1, [string]$BootOverride = '', [int]$MinSinceBoot = 10, [int]$MaxWaitSinceBoot = 15, [int]$VantageSeenSec = 60,
      [string]$ProcName = 'harvesta_pro', [string]$SensorNote = '', [double]$ZoneMin = 20, [int]$SettleSec = 60, [string]$FakeZoneFile = '', [int]$GateMaxMin = 20)
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Base | Out-Null
$res = Join-Path $Base 'runone-result.txt'
function ResLog($m) { ('{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m) | Add-Content $res }
. (Join-Path $Kit 'kit-lib.ps1')
if ($MaxRunSec -le 0) { $MaxRunSec = $DurationSec + 120 }
$capNote = ''
if ($MaxRunSec -gt 1800 -and -not $UserWord) { $MaxRunSec = 1800; $capNote = 'requested cap above 30 min without -UserWord: reduced to 1800 s' }
$lock = Join-Path $Base 'kit.lock'
if (-not (Enter-KitLock $lock)) {   # a second start never touches the first run's result file: it writes its own refusal file (precondition line first there too)
  $rf = Join-Path $Base ('runone-refused-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.txt')
  (Get-KitPrecondition -Exe $Exe -Args2 $Args2 -Data $Data -ProcName $ProcName -Mode 'runone (REFUSED: another run is alive)' -MaxRunSec $MaxRunSec -SensorNote $SensorNote) | Set-Content $rf
  ('{0} REFUSED: another run holds {1} and is alive: nothing started (exit 12)' -f (Get-Date -Format 'HH:mm:ss'), $lock) | Add-Content $rf
  exit 12
}
Remove-Item $res -ErrorAction SilentlyContinue
# ---- (c) precondition FIRST
(Get-KitPrecondition -Exe $Exe -Args2 $Args2 -Data $Data -ProcName $ProcName -Mode 'runone (single app, one ssh session)' -MaxRunSec $MaxRunSec -SensorNote $SensorNote) | Add-Content $res
if ($capNote) { ResLog $capNote }
if ($UserWord) { ResLog ('time cap above 30 min allowed by the user''s word: ' + $UserWord) }
$sshdStart = @(Get-Process sshd -ErrorAction SilentlyContinue).Count
ResLog ('runone v2 start; ONE connection: ssh_connection [{0}]; sshd processes at the start: {1}; hard time cap {2} s' -f $env:SSH_CONNECTION, $sshdStart, $MaxRunSec)
$rc = 0; $hv = $null; $pidFile = Join-Path $Base 'owned.pid'; $stopFile = Join-Path $Out 'SAMP-STOP'; $guardStop = ''
$boot = if ($BootOverride) { [datetime]$BootOverride } else { (Get-CimInstance Win32_OperatingSystem).LastBootUpTime }
$since = { ((Get-Date) - $boot).TotalMinutes }
ResLog ('boot {0}; minutes since boot at the start: {1:N1}; resume rule: {2}' -f $boot.ToString('yyyy-MM-dd HH:mm:ss'), (& $since), $(if ($ResumeMinutes -ge 0) { "resume from sleep, $ResumeMinutes min" } else { 'fresh boot' }))
# ---- 1. wait rule
$vSeen = $null; $decision = ''
while ($true) {
  $m = & $since
  if ($ResumeMinutes -ge 0) { if ($m -ge $ResumeMinutes) { $decision = "resume rule: $ResumeMinutes min passed"; break } }
  else {
    $v = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -like 'LenovoVantage-*' })
    if ($v.Count -and -not $vSeen) { $vSeen = Get-Date; ResLog ('Vantage add-ins seen at {0} min since boot ({1} processes)' -f [math]::Round($m, 1), $v.Count) }
    if (-not $v.Count) { $vSeen = $null }
    if ($m -ge $MinSinceBoot -and $vSeen -and (((Get-Date) - $vSeen).TotalSeconds -ge $VantageSeenSec)) { $decision = "10 min since boot and the Vantage add-ins seen running for $VantageSeenSec s"; break }
    if ($m -ge $MaxWaitSinceBoot) { $decision = "$MaxWaitSinceBoot min since boot and the add-ins never held for $VantageSeenSec s"; break }
  }
  Start-Sleep 10
}
ResLog ('wait rule satisfied: {0}; minutes since boot now {1:N1}' -f $decision, (& $since))
$bootMinAtStart = [math]::Round((& $since), 1)
# ---- 2. hvmon (v5, with the hard time cap) at least 60 s before the app
Remove-Item $pidFile -ErrorAction SilentlyContinue
$hvArgs = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Kit 'hvmon.ps1'), '-Out', $Out, '-StartMax', $StartMax, '-PidFile', $pidFile, '-ProcName', $ProcName, '-MaxRunSec', $MaxRunSec, '-SettleSec', $SettleSec)
if ($FakeZoneFile) { $hvArgs += @('-FakeZoneFile', $FakeZoneFile) }
$hv = Start-Process powershell -ArgumentList $hvArgs -PassThru -WindowStyle Hidden; Add-KitOwn $hv
ResLog ('hvmon pid {0} started (the only helper)' -f $hv.Id)
$cool = Join-Path $Out 'COOL.txt'; $c = ''; $t0 = Get-Date
while (((Get-Date) - $t0).TotalMinutes -lt $GateMaxMin) { Start-Sleep 5; $c = (Get-Content $cool -ErrorAction SilentlyContinue | Select-Object -First 1); if ($c -match '^(OK \d+ C|NOT COOLED)') { break }; if ($hv.HasExited) { $c = 'NOT COOLED (hvmon exited before the gate)'; break } }
ResLog ('gate: {0}' -f $c)
$samp = Join-Path $Out 'samp.csv'
if ($c -notmatch '^OK \d+ C') { ResLog 'NOT STARTED: the gate did not say OK'; $rc = 5 }
else {
  # ---- 3. launch, guarded wait, close
  & (Join-Path $Kit 'launch-own.ps1') -Exe $Exe -Args2 $Args2 -Data $Data -Note $Note -Base $Base -ProcName $ProcName
  ResLog ('launch: {0}' -f ((Get-Content (Join-Path $Base 'launch-result.txt') -ErrorAction SilentlyContinue) -join ' | '))
  if (Test-Path $pidFile) {
    $id = [int](Get-Content $pidFile | Select-Object -First 1); $app = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($app) { Add-KitOwn $app }
    $t1 = Get-Date; $s93 = $null; $s96 = $null; $badSince = $null
    while ($app) {
      $el = ((Get-Date) - $t1).TotalSeconds
      $app.Refresh(); if ($app.HasExited) { break }
      if ($el -ge $DurationSec) { break }
      if ($el -ge $MaxRunSec) { $guardStop = 'time'; ResLog ('TIME CAP: {0} s reached: closing the app' -f $MaxRunSec); break }
      if ($hv.HasExited) { $guardStop = 'hvmon gone'; ResLog 'GUARD: hvmon is gone while the app runs (blind): FAIL CLOSED, hard stop of the own app'; Stop-Process -Id $id -Force -ErrorAction SilentlyContinue; break }
      # second guard: hvmon's own newest sample
      $z = Get-KitZone $samp $ZoneMin
      if ($null -eq $z) { if (-not $badSince) { $badSince = Get-Date }; if ((((Get-Date) - $badSince).TotalSeconds -gt 5) -and $el -gt 10) { $guardStop = 'no zone'; ResLog 'GUARD: no valid zone sample for more than 5 s: FAIL CLOSED, hard stop of the own app'; Stop-Process -Id $id -Force -ErrorAction SilentlyContinue; break } }
      else {
        $badSince = $null
        if ($z -ge 96) { if (-not $s96) { $s96 = Get-Date } } else { $s96 = $null }
        if ($z -ge 93) { if (-not $s93) { $s93 = Get-Date } } else { $s93 = $null }
        if ($s96 -and (((Get-Date) - $s96).TotalSeconds -ge 3)) { $guardStop = 'heat'; ResLog ('GUARD: zone {0} C held 3 s at or above 96: HARD STOP of the own app' -f $z); Stop-Process -Id $id -Force -ErrorAction SilentlyContinue; break }
        if ($s93 -and (((Get-Date) - $s93).TotalSeconds -ge 10)) { $guardStop = 'heat'; ResLog ('GUARD: zone {0} C held 10 s at or above 93: plain close' -f $z); break }
      }
      Start-Sleep 2
    }
    & (Join-Path $Kit 'close-own.ps1') -Base $Base -ProcName $ProcName
    ResLog ('close: {0}' -f ((Get-Content (Join-Path $Base 'close-result.txt') -ErrorAction SilentlyContinue) -join ' | '))
    $app = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($app) { $app.Refresh(); if (-not $app.HasExited) { ResLog ('the app did not close: HARD STOP of pid {0}' -f $id); Stop-Process -Id $id -Force -ErrorAction SilentlyContinue; Start-Sleep 2 } }
    if ($guardStop -eq 'time') { $rc = 11 } elseif ($guardStop) { $rc = 7 }
  } else { ResLog 'no owned.pid after the launch: nothing to guard (see the launch line)'; $rc = 4 }
}
# ---- 4. end: stop the helper, then the END PROOF by exact pid
New-Item $stopFile -ItemType File -Force | Out-Null
$clean = Test-KitClean ${function:ResLog} 12
foreach ($tn in 'launch-own', 'close-own') {
  $tk = Get-ScheduledTask -TaskPath '\Harvesta\' -TaskName $tn -ErrorAction SilentlyContinue
  if ($tk) { ResLog ("task \Harvesta\$tn still exists (state $($tk.State)): removing it"); try { Stop-ScheduledTask -TaskPath '\Harvesta\' -TaskName $tn -ErrorAction SilentlyContinue; Unregister-ScheduledTask -TaskPath '\Harvesta\' -TaskName $tn -Confirm:$false -ErrorAction Stop } catch { ResLog ('could not remove: ' + $_.Exception.Message) } }
  else { ResLog ("task \Harvesta\$tn : not present (nothing left scheduled)") }
}
$evf = Join-Path $Out 'events.txt'
$gev = @(); if (Test-Path $evf) { $gev = @(Get-Content $evf | Where-Object { $_ -match 'TIME CAP|HARD STOP|PLAIN CLOSE|FAIL CLOSED|NOT COOLED' }) }
ResLog ('GUARD EVENTS in hvmon events.txt: ' + $(if ($gev.Count) { $gev -join ' | ' } else { 'none (no heat or time stop fired)' }))
if ($rc -eq 0 -and @($gev | Where-Object { $_ -match 'HARD STOP|FAIL CLOSED|PLAIN CLOSE' }).Count) { $rc = 7 } elseif ($rc -eq 0 -and @($gev | Where-Object { $_ -match 'TIME CAP' }).Count) { $rc = 11 }
if ($Data) { ResLog (Get-KitPreconditionCheck $Data) }
$sshdEnd = @(Get-Process sshd -ErrorAction SilentlyContinue).Count
ResLog ('sshd processes at the end: {0} (at the start: {1}); minutes since boot at the start of the run: {2}' -f $sshdEnd, $sshdStart, $bootMinAtStart)
if (-not $clean -and $rc -eq 0) { $rc = 13 }
ResLog ('RESULT: exit {0}; helpers left: {1}' -f $rc, @(Get-KitLive).Count)
Exit-KitLock $lock
exit $rc

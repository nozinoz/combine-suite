# banner-without-driver.ps1 (v2, 27 Nov 2026): from ONE ssh session: precondition line, lock, hvmon v5 (multi-pid, -NoApp, with the hard time cap) >= 60 s first, gate under 58 C, banner-without.ps1 in the user's session (two chunks of three cases), end proof, result. Windows PowerShell 5.1. Own pids only.
# v2 (Yoga kit fix): (a) STOPS ENFORCED: overall hard time cap -MaxRunSec (default 1800 s, above that only with -UserWord) for the whole run; every interactive task is stopped (not just left) at its own timeout; the heat rules stay in hvmon v5 + banner-without.ps1 (two guards); the END PROOF checks by exact pid (and start time) that hvmon and every app pid listed in pids.txt are gone, hard-stops a survivor and writes CLEAN / NOT CLEAN. (b) ONE connection: lock <O>\kit.lock (exit 12 on a second start), no polling logins, sshd count at start and end in the result. (c) the PRECONDITION line is the FIRST line of the result file (<O>\driver-result.txt).
# Exit codes: 0 ran and clean, 5 not cooled, 7 a stop rule fired in the log, 11 time cap, 12 lock held, 13 NOT CLEAN.
# The parameters other than -MaxRunSec/-UserWord exist for the Mini PC dry check (a dummy process instead of Harvesta); the defaults are the Yoga's int.63 paths.
param([string]$Kit = 'C:\HvTest\int63\kit', [string]$O = 'C:\HvTest\int63\heat-banner', [string]$Exe = 'C:\HvTest\int63\harvesta_pro.exe', [string]$Shots = 'C:\HvTest\int63\banner-shots', [string]$DataRoot = 'C:\HvTest\int63\banner-data',
      [int]$MaxRunSec = 1800, [string]$UserWord = '', [switch]$Dummy, [int]$DummySeconds = 25, [int]$SettleSec = 60, [string]$FakeZoneFile = '', [int]$GateWaitMin = 10, [string]$SensorNote = '')
$ErrorActionPreference = 'Continue'
. (Join-Path $Kit 'session-lib.ps1'); . (Join-Path $Kit 'kit-lib.ps1')
New-Item -ItemType Directory -Force $O, $Shots | Out-Null
$res = Join-Path $O 'driver-result.txt'; Remove-Item $res -ErrorAction SilentlyContinue
function ResLog($m) { $l = ('{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m); Add-Content $res $l; $l }
$procName = if ($Dummy) { 'powershell' } else { 'harvesta_pro' }
$capNote = ''; if ($MaxRunSec -gt 1800 -and -not $UserWord) { $MaxRunSec = 1800; $capNote = 'requested cap above 30 min without -UserWord: reduced to 1800 s' }
# ---- (c) precondition FIRST
(Get-KitPrecondition -Exe $Exe -Args2 '--layout/--deck-size/--stemdeck/--screenshot (six "without model" screenshots, one launch each)' -Data $DataRoot -ProcName $(if ($Dummy) { 'dummy' } else { 'harvesta_pro' }) -Mode 'banner-without-driver (six launches, two interactive tasks)' -MaxRunSec $MaxRunSec -SensorNote $SensorNote) | Add-Content $res
if ($capNote) { [void](ResLog $capNote) }
$sshdStart = @(Get-Process sshd -ErrorAction SilentlyContinue).Count
[void](ResLog ('driver v2 start; ONE connection: ssh_connection [{0}]; sshd processes at the start: {1}; hard time cap {2} s' -f $env:SSH_CONNECTION, $sshdStart, $MaxRunSec))
$lock = Join-Path $O 'kit.lock'
if (-not (Enter-KitLock $lock)) { [void](ResLog ('REFUSED: another run holds ' + $lock + ' and is alive: nothing started (exit 12)')); exit 12 }
$startedAt = Get-Date; $deadline = $startedAt.AddSeconds($MaxRunSec); $rc = 0
$pidsF = Join-Path $O 'pids.txt'; Set-Content $pidsF ''; Remove-Item (Join-Path $O 'COOL.txt'), (Join-Path $O 'SAMP-STOP') -ErrorAction SilentlyContinue
$hvArgs = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Kit 'hvmon.ps1'), '-Out', $O, '-NoApp', '-NoAppSeconds', ($MaxRunSec + 120), '-MaxRunSec', ($MaxRunSec + 60), '-SettleSec', $SettleSec, '-PidFile', (Join-Path $O 'none.pid'), '-PidsFile', $pidsF, '-ProcName', $procName)
if ($FakeZoneFile) { $hvArgs += @('-FakeZoneFile', $FakeZoneFile) }
$hv = Start-Process powershell -ArgumentList $hvArgs -PassThru -WindowStyle Hidden; Add-KitOwn $hv
[void](ResLog ('hvmon pid {0} (multi-pid, no single app, time cap {1} s)' -f $hv.Id, ($MaxRunSec + 60)))
$t0 = Get-Date; while (-not (Test-Path (Join-Path $O 'COOL.txt')) -and (((Get-Date) - $t0).TotalMinutes -lt $GateWaitMin) -and -not $hv.HasExited -and ((Get-Date) -lt $deadline)) { Start-Sleep 5 }
$cool = if (Test-Path (Join-Path $O 'COOL.txt')) { (Get-Content (Join-Path $O 'COOL.txt') | Select-Object -First 1) } else { 'no COOL.txt' }
[void](ResLog ('gate: ' + $cool))
$logf = Join-Path $Shots 'banner-without-log.txt'
if ($cool -match '^OK') {
  $runRoot = Join-Path $DataRoot ('run-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
  $samp = Join-Path $O 'samp.csv'
  foreach ($first in 0, 3) {
    $left = [int](($deadline - (Get-Date)).TotalSeconds)
    if ($left -lt 60) { [void](ResLog ('TIME CAP: only {0} s left of {1}: chunk {2} NOT started' -f $left, $MaxRunSec, $first)); $rc = 11; break }
    $sa = "-Samp `"$samp`" -PidsFile `"$pidsF`" -Exe `"$Exe`" -Out `"$Shots`" -DataRoot `"$DataRoot`" -RunRoot `"$runRoot`" -First $first -Count 3 -GateMaxSec $($GateWaitMin * 60)"; if ($Dummy) { $sa += " -Dummy -DummySeconds $DummySeconds" }
    $r = Invoke-InUserSession -Name ('banner-without-' + $first) -Script (Join-Path $Kit 'banner-without.ps1') -ScriptArgs $sa -TimeoutSec ([math]::Min(600, $left))
    [void](ResLog ('chunk ' + $first + ' task result: ' + $r))
    $tail = if (Test-Path $logf) { (Get-Content $logf -Tail 3) -join ' | ' } else { '' }
    if ($tail -match 'STOP|REFUSED|ended by a stop rule|TIMEOUT') { [void](ResLog 'a stop/refusal is in the log: remaining chunks NOT run'); if ($rc -eq 0) { $rc = 7 }; break }
  }
} else { [void](ResLog 'NOT COOLED: banners not started'); $rc = 5 }
# ---- end: stop the helper, then the END PROOF by exact pid. App pids come from pids.txt, but only a process of the right name that started after this driver did is ever treated as ours (a reused pid never is).
New-Item (Join-Path $O 'SAMP-STOP') -ItemType File -Force | Out-Null
foreach ($l in (Get-Content $pidsF -ErrorAction SilentlyContinue)) { $x = 0; if ([int]::TryParse(([string]$l).Trim(), [ref]$x)) { $p = Get-Process -Id $x -ErrorAction SilentlyContinue; if ($p -and $p.ProcessName -eq $procName) { $st = $null; try { $st = $p.StartTime } catch { }; if ($st -and $st -ge $startedAt) { Add-KitOwn $p } } } }
$clean = Test-KitClean ${function:ResLog} 12
foreach ($f in 0, 3) { $tn = 'banner-without-' + $f; $tk = Get-ScheduledTask -TaskPath '\Harvesta\' -TaskName $tn -ErrorAction SilentlyContinue; if ($tk) { [void](ResLog ("task \Harvesta\$tn still exists (state $($tk.State)): stopping and removing it")); try { Stop-ScheduledTask -TaskPath '\Harvesta\' -TaskName $tn -ErrorAction SilentlyContinue; Unregister-ScheduledTask -TaskPath '\Harvesta\' -TaskName $tn -Confirm:$false -ErrorAction Stop } catch { [void](ResLog ('could not remove: ' + $_.Exception.Message)) } } else { [void](ResLog ("task \Harvesta\$tn : not present (nothing left scheduled)")) } }
if (Test-Path $logf) { Get-Content $logf | ForEach-Object { [void](ResLog ('banner log: ' + $_)) } }
$evf = Join-Path $O 'events.txt'; $gev = @(); if (Test-Path $evf) { $gev = @(Get-Content $evf | Where-Object { $_ -match 'TIME CAP|HARD STOP|PLAIN CLOSE|FAIL CLOSED|NOT COOLED' }) }
[void](ResLog ('GUARD EVENTS in hvmon events.txt: ' + $(if ($gev.Count) { $gev -join ' | ' } else { 'none (no heat or time stop fired)' })))
$sshdEnd = @(Get-Process sshd -ErrorAction SilentlyContinue).Count
[void](ResLog ('sshd processes at the end: {0} (at the start: {1})' -f $sshdEnd, $sshdStart))
if (-not $clean -and $rc -eq 0) { $rc = 13 }
[void](ResLog ('RESULT: exit {0}; helpers left: {1}' -f $rc, @(Get-KitLive).Count))
Exit-KitLock $lock
exit $rc

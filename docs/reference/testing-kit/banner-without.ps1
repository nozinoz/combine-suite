# banner-without.ps1 (v2, 27 Nov): the SIX "without model" stems-banner screenshots only (no model, no separation). Runs INSIDE the signed-in user's session (started by banner-without-driver.ps1 through Invoke-InUserSession). Own pids only; refuses when another harvesta_pro runs; an empty models folder per case under a run-stamped folder; nothing deleted.
# RULES (after 26 Nov: v1 read the zone by WMI, which returned -1 in the user's session, so its stop rule was blind while every launch spiked the zone to 79-96 C):
#  1. NEVER BLIND: the zone comes ONLY from hvmon's own samples (-Samp, the newest row of samp.csv, must be younger than 5 s and a number 20-120 C). No valid zone at the start or at any later check = REFUSE / STOP (exit 5), nothing is launched.
#  2. COOL-DOWN GATE before EVERY launch: the zone must be under 58 C for 20 s in a row (max wait 10 min, else stop, exit 6).
#  3. STOP RULES while a screenshot runs (checked every second from the same samples): zone >= 93 C for 10 s in a row = plain close of the OWN pid; >= 96 C for 3 s in a row = hard stop of the OWN pid; the case timeout is 90 s. Either stop ends the whole run (exit 7): no further case.
#  4. hvmon v4 runs in multi-pid mode with the same pids file: it guards every launched pid by itself (hard stop 96 C/3 s from the first second, plain close 93 C/10 s, fail closed on no zone); this script's own checks are a second guard.
#  5. The log (banner-without-log.txt) records the zone before, during (peak) and after each case.
# CHUNKS (task limit): -First/-Count run only cases First..First+Count-1 (the driver runs 3 cases per interactive task, each task under the 10-minute task limit, sharing one -RunRoot). -Dummy (TEST ONLY, used by banner-guard-dry-check.ps1): launches a harmless sleeping powershell instead of Harvesta for -DummySeconds; every guard behaves the same.
param([string]$Samp = 'C:\HvTest\int63\heat-banner\samp.csv', [string]$PidsFile = 'C:\HvTest\int63\heat-banner\pids.txt',
      [string]$Exe = 'C:\HvTest\int63\harvesta_pro.exe', [string]$Out = 'C:\HvTest\int63\banner-shots', [string]$DataRoot = 'C:\HvTest\int63\banner-data', [string]$RunRoot = '',
      [int]$First = 0, [int]$Count = 6, [switch]$Dummy, [int]$DummySeconds = 25, [int]$GateMaxSec = 600)
$exe = $Exe
$song = 'C:\Users\nozzi\Music\1\Afrikan Roots - iLizwe (Instrumental Mix) [DJdownloadMe.com].mp3'
$out = $Out; $dataRoot = $DataRoot
$log = Join-Path $out 'banner-without-log.txt'
New-Item -ItemType Directory -Force $out | Out-Null
$runRoot = if ($RunRoot) { $RunRoot } else { Join-Path $dataRoot ('run-' + (Get-Date -Format 'yyyyMMdd-HHmmss')) }; New-Item -ItemType Directory -Force $runRoot | Out-Null
function L($m) { ('{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m) | Add-Content $log }
function Zone {   # newest hvmon sample (time,elapsed_s,tempC,...): a number, or $null when missing/stale/invalid
  try {
    $fs = [System.IO.File]::Open($Samp, 'Open', 'Read', 'ReadWrite'); $sr = New-Object System.IO.StreamReader($fs); $all = $sr.ReadToEnd(); $sr.Close(); $fs.Close()
    $last = ($all -split "`n" | Where-Object { $_.Trim() } | Select-Object -Last 1).Split(',')
    $age = ((Get-Date) - [datetime]::ParseExact($last[0], 'HH:mm:ss', $null)).TotalSeconds; if ($age -lt -43000) { $age += 86400 }
    $t = [double]$last[2]
    if ($age -le 5 -and $t -ge 20 -and $t -le 120) { return $t }
  } catch { }
  return $null
}
$z0 = Zone; if ($null -eq $z0) { L 'REFUSED: no valid zone from hvmon samples (missing/stale/invalid): nothing launched'; exit 5 }
$cases = @(
  @{ n = 'Full'; layout = 'Essential'; size = 'Full'; decks = $null }, @{ n = 'Small'; layout = 'Essential'; size = 'Small'; decks = $null },
  @{ n = 'Micro'; layout = 'Essential'; size = 'Micro'; decks = $null }, @{ n = 'ParallelSlim'; layout = 'Essential'; size = 'Parallel Slim'; decks = $null },
  @{ n = 'ParallelFull'; layout = 'Essential'; size = 'Parallel Full'; decks = $null }, @{ n = 'Extended4Adv'; layout = 'Extended'; size = 'Advanced'; decks = '4' })
L "start; runRoot $runRoot; song $song; zone $z0 C"
$lastPid = $null
foreach ($c in ($cases | Select-Object -Skip $First -First $Count)) {
  if ($lastPid) { for ($w = 0; $w -lt 40 -and (Get-Process -Id $lastPid -ErrorAction SilentlyContinue); $w++) { Start-Sleep -Milliseconds 500 } }
  $others = @(Get-Process harvesta_pro -ErrorAction SilentlyContinue)
  if ($others.Count) { L "REFUSED: harvesta_pro already running (pid $($others.Id -join ',')), not mine: stopping"; exit 3 }
  # cool-down gate: under 58 C for 20 s in a row, max 10 min
  $coolSince = $null; $g0 = Get-Date
  while ($true) {
    $z = Zone; if ($null -eq $z) { L "STOP: no valid zone during the cool-down gate before $($c.n)"; exit 5 }
    if ($z -lt 58) { if (-not $coolSince) { $coolSince = Get-Date }; if (((Get-Date) - $coolSince).TotalSeconds -ge 20) { break } } else { $coolSince = $null }
    if (((Get-Date) - $g0).TotalSeconds -gt $GateMaxSec) { L "STOP: zone $z C after $GateMaxSec s of waiting before $($c.n): not cooled"; exit 6 }
    Start-Sleep -Seconds 2
  }
  L "gate OK before $($c.n): zone $z C (waited $([int]((Get-Date) - $g0).TotalSeconds) s)"
  $data = Join-Path $runRoot "without-$($c.n)"; New-Item -ItemType Directory -Force (Join-Path $data 'Harvesta\models') | Out-Null
  $png = Join-Path $out "stem-without-model-$($c.n).png"
  $env:HARVESTA_DATA_DIR = $data; $env:HARVESTA_NOTE_DIR = "$data\notes"
  $a = @('--layout', $c.layout); if ($c.decks) { $a += @('--decks', $c.decks) }
  $a += @('--deck-size', "`"$($c.size)`"", '--stemdeck', "A=`"$song`"", '--screenshot', "`"$png`"")
  $p = if ($Dummy) { Start-Process powershell -ArgumentList '-NoProfile', '-Command', "Start-Sleep $DummySeconds" -PassThru -WindowStyle Hidden } else { Start-Process $exe -ArgumentList $a -PassThru }; $lastPid = $p.Id; Add-Content $PidsFile $p.Id   # hvmon (-PidsFile) guards this pid too
  Remove-Item Env:HARVESTA_DATA_DIR, Env:HARVESTA_NOTE_DIR -ErrorAction SilentlyContinue
  $t0 = Get-Date; $peak = 0; $s93 = $null; $s96 = $null; $stopped = ''
  while (-not $p.HasExited -and ((Get-Date) - $t0).TotalSeconds -lt 90) {
    $z = Zone
    if ($null -eq $z) { Stop-Process -Id $p.Id -Force; $stopped = 'no valid zone during the run: hard stop of own pid'; break }
    if ($z -gt $peak) { $peak = $z }
    if ($z -ge 93) { if (-not $s93) { $s93 = Get-Date } } else { $s93 = $null }
    if ($z -ge 96) { if (-not $s96) { $s96 = Get-Date } } else { $s96 = $null }
    if ($s96 -and ((Get-Date) - $s96).TotalSeconds -ge 3) { Stop-Process -Id $p.Id -Force; $stopped = "96 C for 3 s: hard stop of own pid $($p.Id)"; break }
    if ($s93 -and ((Get-Date) - $s93).TotalSeconds -ge 10) { [void]$p.CloseMainWindow(); $stopped = "93 C for 10 s: plain close of own pid $($p.Id)"; $null = $p.WaitForExit(15000); if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force; $stopped += ' (did not close in 15 s: hard stop of own pid)' }; break }
    Start-Sleep -Milliseconds 1000
  }
  if (-not $p.HasExited -and -not $stopped) { Stop-Process -Id $p.Id -Force; L "TIMEOUT $($c.n): stopped own pid $($p.Id)" }
  L ("{0}: {1} bytes, peak zone {2} C, zone now {3} C{4}" -f $c.n, $(if (Test-Path $png) { (Get-Item $png).Length } else { 'no file' }), $peak, (Zone), $(if ($stopped) { '; STOPPED: ' + $stopped } else { '' }))
  if ($stopped) { L 'run ended by a stop rule: no further case'; exit 7 }
}
L 'done'

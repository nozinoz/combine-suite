# kit-lib.ps1 (v1, 27 Nov 2026): shared guard helpers of the Yoga kit, used by runone.ps1 and banner-without-driver.ps1. Windows PowerShell 5.1, ASCII only, UTF-8 without BOM.
# Dot-source:  . (Join-Path $here 'kit-lib.ps1')
# What it gives (all "own pids only": a process counts as ours only when BOTH its pid and its start time match what we recorded, so a reused pid is never touched):
#   Add-KitOwn / Get-KitLive / Test-KitClean   the list of every process we started (app, hvmon, ...), and the end-of-run proof that each is gone (hard stop after a grace, then re-check by exact pid)
#   Get-KitPrecondition                        the PRECONDITION line (build from the exe's --build-info, flags, tracks, soak, DJ mode, priority, stems, minutes since boot, caps), written FIRST in every result file
#   Get-KitPreconditionCheck                   the same facts read back from the app's OWN health log after the run
#   Enter-KitLock / Exit-KitLock               ONE run at a time per kit folder: a second start while the first is alive refuses (exit 12); a stale lock (dead pid) is replaced
#   Get-KitZone                                the newest hvmon sample as a number, or $null when missing / stale (> 5 s) / not a number / outside the valid range; never a WMI read
$script:KitOwn = @{}; $script:KitOwnName = @{}

function Add-KitOwn($p) {
  $t = 0; try { $t = $p.StartTime.ToUniversalTime().Ticks } catch { }
  $script:KitOwn[[int]$p.Id] = $t; $script:KitOwnName[[int]$p.Id] = [string]$p.ProcessName
}
function Get-KitLive {
  $r = @()
  foreach ($k in @($script:KitOwn.Keys)) {
    $p = Get-Process -Id $k -ErrorAction SilentlyContinue
    if ($p) { $t = 0; try { $t = $p.StartTime.ToUniversalTime().Ticks } catch { }; if ($script:KitOwn[$k] -eq 0 -or $t -eq 0 -or $t -eq $script:KitOwn[$k]) { $r += $p } }
  }
  return $r
}
function Stop-KitOwn {
  foreach ($p in @(Get-KitLive)) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
}
function Test-KitClean($ResLog, [int]$GraceSec = 10) {
  # every process we started must be gone: wait up to GraceSec, then hard stop what is left (by exact pid), then check again
  $t0 = Get-Date; $live = @(Get-KitLive)
  while ($live.Count -and (((Get-Date) - $t0).TotalSeconds -lt $GraceSec)) { Start-Sleep 1; $live = @(Get-KitLive) }
  $forced = @()
  if ($live.Count) { foreach ($p in $live) { $forced += $p.Id; Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }; Start-Sleep 3; $live = @(Get-KitLive) }
  $all = (@($script:KitOwn.Keys | Sort-Object) | ForEach-Object { 'pid {0} ({1})' -f $_, $script:KitOwnName[$_] }) -join ', '
  if ($forced.Count) { $null = & $ResLog ('hard stop was needed at the end for pid ' + ($forced -join ',')) }
  if ($live.Count) { $null = & $ResLog ('NOT CLEAN: still alive after the hard stop: ' + (($live | ForEach-Object { 'pid {0} ({1})' -f $_.Id, $_.ProcessName }) -join ', ')); return $false }
  $null = & $ResLog ('CLEAN: every process this run started is gone, checked by exact pid and start time: ' + $(if ($all) { $all } else { '(none was started)' })); return $true
}

function Get-KitZone([string]$Samp, [double]$Min = 20, [double]$Max = 120) {
  try {
    $fs = [System.IO.File]::Open($Samp, 'Open', 'Read', 'ReadWrite'); $sr = New-Object System.IO.StreamReader($fs); $all = $sr.ReadToEnd(); $sr.Close(); $fs.Close()
    $last = ($all -split "`n" | Where-Object { $_.Trim() } | Select-Object -Last 1).Split(',')
    $age = ((Get-Date) - [datetime]::ParseExact($last[0], 'HH:mm:ss', $null)).TotalSeconds; if ($age -lt -43000) { $age += 86400 }
    $t = [double]$last[2]
    if ($age -le 5 -and $t -ge $Min -and $t -le $Max) { return $t }
  } catch { }
  return $null
}

function Enter-KitLock([string]$LockFile) {
  # returns $true when this run now holds the lock; $false when another live run holds it. The lock names the pid and its start time.
  if (Test-Path $LockFile) {
    $l = @(Get-Content $LockFile -ErrorAction SilentlyContinue)
    if ($l.Count -ge 2) { $p = Get-Process -Id ([int]$l[0]) -ErrorAction SilentlyContinue; if ($p) { $t = 0; try { $t = $p.StartTime.ToUniversalTime().Ticks } catch { }; if ($t -eq [int64]$l[1] -or $t -eq 0) { return $false } } }
  }
  $me = Get-Process -Id $PID; $t = 0; try { $t = $me.StartTime.ToUniversalTime().Ticks } catch { }
  @([string]$PID, [string]$t, (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), ('ssh: ' + $env:SSH_CONNECTION)) | Set-Content $LockFile
  return $true
}
function Exit-KitLock([string]$LockFile) { try { $l = @(Get-Content $LockFile -ErrorAction SilentlyContinue); if ($l.Count -and [int]$l[0] -eq $PID) { Remove-Item $LockFile -ErrorAction SilentlyContinue } } catch { } }

function Get-KitAudioTimer {
  # ONE-SHOT facts for the precondition line (HV-240): audio device(s) and the system timer resolution (NtQueryTimerResolution: current resolution in ms; 15.6 = default, 1.0 / 0.5 = some program asked for a finer timer)
  $aud = 'audio device unknown'
  try { $n = @(Get-CimInstance Win32_SoundDevice -ErrorAction Stop | ForEach-Object { $_.Name }); if ($n.Count) { $aud = 'audio device(s): ' + ($n -join ' / ') + ' (installed sound devices, one read; the app''s own audio line names the opened endpoint)' } } catch { $aud = 'audio device read failed: ' + $_.Exception.Message }
  $tim = 'timer resolution unknown'
  try {
    if (-not ('KitNt' -as [type])) { Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class KitNt { [DllImport("ntdll.dll")] public static extern int NtQueryTimerResolution(out uint Min, out uint Max, out uint Cur); }' }
    [uint32]$mn = 0; [uint32]$mx = 0; [uint32]$cu = 0
    if ([KitNt]::NtQueryTimerResolution([ref]$mn, [ref]$mx, [ref]$cu) -eq 0) { $tim = 'timer resolution now {0:N2} ms (finest {1:N2} ms, coarsest {2:N2} ms)' -f ($cu / 10000.0), ($mx / 10000.0), ($mn / 10000.0) }
  } catch { $tim = 'timer resolution read failed: ' + $_.Exception.Message }
  return ($aud + '; ' + $tim)
}
function Get-KitPrecondition([string]$Exe, [string]$Args2, [string]$Data, [string]$ProcName, [string]$Mode, [int]$MaxRunSec, [string]$SensorNote = '') {
  # pre-launch facts; "build" comes from the exe itself (--build-info only, never --help), run with a 15 s hard cap on our own child pid
  $build = 'n/a'
  if ($ProcName -eq 'harvesta_pro' -and $Exe -and (Test-Path -LiteralPath $Exe -PathType Leaf)) {
    try {
      $o = [System.IO.Path]::GetTempFileName(); $p = Start-Process -FilePath $Exe -ArgumentList '--build-info' -PassThru -WindowStyle Hidden -RedirectStandardOutput $o
      if (-not $p.WaitForExit(15000)) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; $build = 'build-info did not return in 15 s (own child stopped)' }
      else { $build = ((Get-Content $o -ErrorAction SilentlyContinue | Select-Object -First 1) -as [string]); if (-not $build) { $build = 'build-info printed nothing' } }
      Remove-Item $o -ErrorAction SilentlyContinue
    } catch { $build = 'build-info failed: ' + $_.Exception.Message }
  } elseif ($ProcName -ne 'harvesta_pro') { $build = 'dummy process ' + $ProcName + ' (dry check, not Harvesta)' } else { $build = 'exe not found: ' + $Exe }
  $loads = @([regex]::Matches([string]$Args2, '--load\s+(\S+)') | ForEach-Object { $_.Groups[1].Value }); $loaded = if ($loads.Count) { $loads -join ' ' } else { 'none given (demo grooves or nothing)' }
  $soak = if ([string]$Args2 -match '--soak\s+(\d+)') { $Matches[1] + ' min requested' } else { 'no --soak' }
  $dj = if ([string]$Args2 -match '--dj-mode\s+(\S+)') { $Matches[1] } else { 'none' }
  $models = if ($Data) { Join-Path $Data 'Harvesta\models' } else { '' }
  $stems = if ($models -and (Test-Path $models) -and @(Get-ChildItem $models -Recurse -File -ErrorAction SilentlyContinue).Count) { 'model present in ' + $models } else { 'stems_unavailable (no model files under ' + $models + ')' }
  $boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime; $since = [math]::Round(((Get-Date) - $boot).TotalMinutes, 1)
  return ('PRECONDITION: build {0}; flags {1}; loaded {2}; soak_start {3} (the app''s own soak_start event is read back after the run); DJ mode {4}; priority class normal (Start-Process, nothing changed); stems {5}; minutes since boot {6}; machine {7}; mode {8}; hard time cap {9} s; heat rules: start under 58 C, plain close 93 C held 10 s, hard stop 96 C held 3 s, fail closed on no valid zone; {11}; {10}' -f $build, $(if ($Args2) { $Args2 } else { '(none)' }), $loaded, $soak, $dj, $stems, $since, $env:COMPUTERNAME, $Mode, $MaxRunSec, $(if ($SensorNote) { $SensorNote } else { 'temperature sensor: see the hvmon events line' }), (Get-KitAudioTimer))
}
function Get-KitPreconditionCheck([string]$Data) {
  # the same facts from the app's OWN health log (newest health-*.jsonl under the data folder); empty data folder or no log = say so
  $dirs = @((Join-Path $Data 'Harvesta\logs'), (Join-Path $Data 'logs')) | Where-Object { Test-Path $_ }
  $f = $null; foreach ($d in $dirs) { $x = Get-ChildItem $d -Filter 'health-*.jsonl' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1; if ($x) { $f = $x; break } }
  if (-not $f) { return 'PRECONDITION-CHECK (from the health log): no health-*.jsonl found under ' + $Data }
  $lines = @(Get-Content $f.FullName -ErrorAction SilentlyContinue)
  $pick = @($lines | Where-Object { $_ -match 'soak_start|build|dj_mode|priority|stems_unavailable|stems_model' } | Select-Object -First 6)
  return ('PRECONDITION-CHECK (from {0}, {1} lines): {2}' -f $f.Name, $lines.Count, $(if ($pick.Count) { ($pick | ForEach-Object { $_.Substring(0, [math]::Min(220, $_.Length)) }) -join ' || ' } else { 'none of soak_start / build / dj_mode / priority / stems lines found: the scenario may NOT have happened, read the log before any result' }))
}

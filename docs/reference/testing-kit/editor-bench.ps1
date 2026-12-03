# editor-bench.ps1 (27 Nov 2026, V2-074 step 2): runs INSIDE the signed-in user's session (started by editor-bench-driver.ps1 via session-lib Invoke-InUserSession). ONE editor per run.
# Measures: cold start (3 launches, window ready = MainWindowHandle set and Responding), idle RAM (60 s after ready), open-the-copy (1 s samples for 90 s: RAM, CPU % of all 8 logical cpus, time until the title shows the file name).
# SAFETY: own pids only (exact pid + start-time check, never by name); the zone comes ONLY from the Thermal Zone Information counter, read every second; no valid zone = refuse/stop (fail closed). Gate: under 58 C before every launch (max 10 min). Plain close at >= 93 C held 10 s, hard stop at >= 96 C held 3 s. Never opens anything in a Music folder (the source is the copy C:\HvTest\editor-bench\src\test10.wav).
param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Exe, [string]$ExtraArgs = '', [string]$Wav = 'C:\HvTest\editor-bench\src\test10.wav', [string]$Out = 'C:\HvTest\editor-bench\logs')
$log = Join-Path $Out ("bench-$Name.txt"); $csv = Join-Path $Out ("bench-$Name-open.csv")
function L($m) { ('{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m) | Add-Content $log }
$script:maxZ = 0; $script:over93 = 0; $script:over96 = 0; $script:stopped = $null
$script:pc = New-Object System.Diagnostics.PerformanceCounter('Thermal Zone Information', 'Temperature', '\_TZ.THM0'); [void]$script:pc.NextValue()
function Zone { try { $t = $script:pc.NextValue() - 273.15; if ($t -ge 20 -and $t -le 120) { return [math]::Round($t, 1) } } catch { }; return $null }   # ONE counter object created once (Get-Counter per call heated the Yoga 55 -> 76 C, 27 Nov)
function Tree($rootPid) { $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId; $ids = @($rootPid); $n = 0; while ($n -ne $ids.Count) { $n = $ids.Count; foreach ($p in $all) { if ($ids -contains $p.ParentProcessId -and $ids -notcontains $p.ProcessId) { $ids += $p.ProcessId } } }; $ids }
function StopOwn($proc, $why) { if ($proc -and -not $proc.HasExited) { L "STOP ($why): pid $($proc.Id)"; $script:stopped = $why; [void]$proc.CloseMainWindow(); Start-Sleep 3; if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force } } }
function Guard($proc) { $z = Zone; if ($null -eq $z) { StopOwn $proc 'no valid zone, fail closed'; return $null }; if ($z -gt $script:maxZ) { $script:maxZ = $z }
  if ($z -ge 96) { $script:over96++ } else { $script:over96 = 0 }; if ($z -ge 93) { $script:over93++ } else { $script:over93 = 0 }
  if ($script:over96 -ge 3) { StopOwn $proc "hard stop zone $z" } elseif ($script:over93 -ge 10) { StopOwn $proc "plain close zone $z" }; return $z }
function Gate { $t0 = Get-Date; $ok = 0; while (((Get-Date) - $t0).TotalSeconds -lt 240) { $z = Zone; if ($null -eq $z) { L 'REFUSED: no valid zone'; exit 5 }; if ($z -gt $script:maxZ) { $script:maxZ = $z }; if ($z -lt 58) { $ok++ } else { $ok = 0 }; if (([int]((Get-Date) - $t0).TotalSeconds) % 20 -lt 2) { L "gate wait: zone $z ok-count $ok" }; if ($ok -ge 20) { L "gate OK zone $z C"; return }; Start-Sleep 1 }; L 'REFUSED: not cooled in 4 min'; exit 6 }
function Launch($a) { $sp = @{ FilePath = $Exe; PassThru = $true }; if ($a) { $sp.ArgumentList = $a }; $p = Start-Process @sp; $p }
function CloseOwn($p) { if ($p -and -not $p.HasExited) { [void]$p.CloseMainWindow(); for ($i = 0; $i -lt 20 -and -not $p.HasExited; $i++) { Start-Sleep -Milliseconds 500 }; if (-not $p.HasExited) { L "pid $($p.Id) did not close by itself: Stop-Process on that exact pid"; Stop-Process -Id $p.Id -Force } } ; Start-Sleep 3 }
function WaitReady($p, $sw, $maxSec) { while ($sw.Elapsed.TotalSeconds -lt $maxSec) { $p.Refresh(); if ($p.HasExited) { return $null }; if ($p.MainWindowHandle -ne 0 -and $p.Responding) { return [math]::Round($sw.Elapsed.TotalSeconds, 2) }; [void](Guard $p); Start-Sleep -Milliseconds 100 }; return $null }
$z0 = Zone; if ($null -eq $z0) { L 'REFUSED: no valid zone at start'; exit 5 }
L "start $Name exe $Exe; zone $z0 C; cpus 8; wav $Wav"
$starts = @()
foreach ($run in 1..3) {
  Gate; $sw = [Diagnostics.Stopwatch]::StartNew(); $p = Launch ''
  $t = WaitReady $p $sw 90; $starts += $t; L "cold start run ${run}: $t s (pid $($p.Id)); zone $(Zone)"
  if ($run -eq 3 -and $t) {
    Start-Sleep 60; $ids = Tree $p.Id; $ws = 0; $pm = 0; foreach ($i in $ids) { $q = Get-Process -Id $i -ErrorAction SilentlyContinue; if ($q) { $ws += $q.WorkingSet64; $pm += $q.PrivateMemorySize64 } }
    L ("IDLE 60 s after ready: tree {0} procs, working set {1:N0} MB, private {2:N0} MB; zone {3}" -f $ids.Count, ($ws / 1MB), ($pm / 1MB), (Zone))
  }
  CloseOwn $p; if ($script:stopped) { L 'run stopped by a guard'; exit 7 }
}
# open the copy
Gate; $a = if ($ExtraArgs) { "$ExtraArgs `"$Wav`"" } else { "`"$Wav`"" }
$sw = [Diagnostics.Stopwatch]::StartNew(); $p = Launch $a; $base = [IO.Path]::GetFileNameWithoutExtension($Wav)
"t_s,ram_ws_mb,ram_private_mb,cpu_pct_of_all,title,zone" | Set-Content $csv
$prevCpu = 0; $prevT = $sw.Elapsed.TotalSeconds; $titleAt = $null; $readyAt = $null
while ($sw.Elapsed.TotalSeconds -lt 90 -and -not $p.HasExited) {
  Start-Sleep -Seconds 1; $ids = Tree $p.Id; $ws = 0; $pm = 0; $cpu = 0
  foreach ($i in $ids) { $q = Get-Process -Id $i -ErrorAction SilentlyContinue; if ($q) { $ws += $q.WorkingSet64; $pm += $q.PrivateMemorySize64; try { $cpu += $q.TotalProcessorTime.TotalSeconds } catch { } } }
  $now = $sw.Elapsed.TotalSeconds; $pct = if ($now -gt $prevT) { [math]::Round((($cpu - $prevCpu) / ($now - $prevT)) * 100 / 8, 1) } else { 0 }; $prevCpu = $cpu; $prevT = $now
  $p.Refresh(); $title = $p.MainWindowTitle; if (-not $readyAt -and $p.MainWindowHandle -ne 0 -and $p.Responding) { $readyAt = [math]::Round($now, 1) }
  if (-not $titleAt -and $title -match [regex]::Escape($base)) { $titleAt = [math]::Round($now, 1) }
  $z = Guard $p; ('{0:N1},{1:N0},{2:N0},{3},"{4}",{5}' -f $now, ($ws / 1MB), ($pm / 1MB), $pct, $title.Replace('"', ''), $z) | Add-Content $csv
  if ($script:stopped) { break }
}
L "open-the-copy: window ready at $readyAt s, title shows file name at $titleAt s; samples in $csv"
CloseOwn $p
$rows = Import-Csv $csv; $r = $rows | Select-Object -Skip 1
if ($r) { L ("OPEN stats: RAM ws peak {0:N0} MB avg {1:N0} MB; private peak {2:N0} MB; CPU peak {3} % avg {4:N1} % (of all 8 cpus)" -f ($r | Measure-Object ram_ws_mb -Maximum).Maximum, ($r | Measure-Object ram_ws_mb -Average).Average, ($r | Measure-Object ram_private_mb -Maximum).Maximum, ($r | Measure-Object cpu_pct_of_all -Maximum).Maximum, ($r | Measure-Object cpu_pct_of_all -Average).Average) }
L ("cold starts: {0}; highest zone this editor {1} C; stopped: {2}; END" -f ($starts -join ' / '), $script:maxZ, $script:stopped)

# vwatch.ps1: ONE process, ONE ssh session, read-only. Looks once a minute (one process list + the three service states) until a process matching -Pattern appears;
# then every 5 s for 60 s (what started, temperature, total CPU, privileged/DPC), then once a minute again until the matching processes are gone, then 5 more minutes after that. Hard cap -MaxMinutes. Starts or stops nothing.
param([string]$Out = 'C:\HvTest\trace\vwatch.txt', [string]$Pattern = 'LenovoVantage|Vantage', [int]$MaxMinutes = 30, [int]$AfterGoneMinutes = 5, [string[]]$Svc = @('LenovoVantageService', 'LenovoSmartStandby', 'SmartSenseAddin'))
$ErrorActionPreference = 'SilentlyContinue'
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null; Remove-Item $Out -ErrorAction SilentlyContinue
function W($m) { ('{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m) | Add-Content $Out }
function PC($cat, $name, $inst) { try { $c = New-Object System.Diagnostics.PerformanceCounter($cat, $name, $inst, $true); [void]$c.NextValue(); return $c } catch { return $null } }
$tz = @(); try { $cat = New-Object System.Diagnostics.PerformanceCounterCategory('Thermal Zone Information'); foreach ($i in $cat.GetInstanceNames()) { $tz += (PC 'Thermal Zone Information' 'Temperature' $i) } } catch {}
$cTot = PC 'Processor' '% Processor Time' '_Total'; $cPriv = PC 'Processor' '% Privileged Time' '_Total'; $cDpc = PC 'Processor' '% DPC Time' '_Total'
function Temp() { $b = 0; foreach ($c in $tz) { if ($c) { $v = $c.NextValue(); if ($v -gt $b) { $b = $v } } }; if ($b -gt 0) { return [int][math]::Round($b - 273.15) } else { return '' } }
function V($c) { if ($null -ne $c) { try { return [math]::Round($c.NextValue(), 1) } catch { return '' } } else { return '' } }
function Procs() { @(Get-Process | Where-Object { $_.ProcessName -match $Pattern }) }
function SvcLine() { ($Svc | ForEach-Object { $s = Get-CimInstance Win32_Service -Filter "Name='$_'"; '{0}={1}' -f $_, $s.State }) -join ' ' }
$t0 = Get-Date; $seen = $false; $goneAt = $null; $last = @{}
W ('vwatch start; pattern {0}; services: {1}' -f $Pattern, (SvcLine))
while (((Get-Date) - $t0).TotalMinutes -lt $MaxMinutes) {
  $p = Procs
  if ($p.Count -and -not $seen) {
    $seen = $true; $goneAt = $null; W ('APPEARED: {0} process(es): {1}' -f $p.Count, (($p | ForEach-Object { '{0}(pid {1}, parent start {2})' -f $_.ProcessName, $_.Id, $(try { $_.StartTime.ToString('HH:mm:ss') } catch { '?' }) }) -join '; '))
    W ('services now: ' + (SvcLine))
    for ($i = 0; $i -lt 12; $i++) { Start-Sleep 5; $q = Procs; W ('+{0,2} s: temp {1} C, total CPU {2}%, privileged {3}%, DPC {4}%, matching processes {5}: {6}' -f (($i + 1) * 5), (Temp), (V $cTot), (V $cPriv), (V $cDpc), $q.Count, (($q | ForEach-Object { $_.ProcessName } | Sort-Object -Unique) -join ',')) }
    W ('services after 60 s: ' + (SvcLine))
  }
  if ($seen -and -not $p.Count) { if (-not $goneAt) { $goneAt = Get-Date; W 'GONE: no matching process any more; now watching 5 more minutes'; W ('services at that point: ' + (SvcLine)) } elseif (((Get-Date) - $goneAt).TotalMinutes -ge $AfterGoneMinutes) { W ('state after {0} min: matching processes {1}; services: {2}' -f $AfterGoneMinutes, (Procs).Count, (SvcLine)); break } }
  elseif ($seen -and $p.Count) { $goneAt = $null }
  $key = ($p | ForEach-Object { $_.ProcessName } | Sort-Object -Unique) -join ','
  if ($key -ne $last['k']) { $last['k'] = $key; if ($seen) { W ('set of matching processes: ' + $key + ' (count ' + $p.Count + ')') } }
  W ('look: matching {0}; temp {1} C; total CPU {2}%; services {3}' -f $p.Count, (Temp), (V $cTot), (SvcLine))
  Start-Sleep 55
}
W 'vwatch end (helpers left: 0)'

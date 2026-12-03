# hvwatch.ps1: NO app needed. 1 s rows: temp (named zone), total CPU % (Processor Time, Processor Utility), top 5 programs by CPU (Get-Process deltas, every 2 s), GPU sum % (every 5 s). Marks jumps (>=10 C in 5 s, or >=85 C). Never closes or stops anything.
param([string]$Out = 'C:\HvTest\heat9', [int]$Seconds = 900)
New-Item -ItemType Directory -Force $Out | Out-Null
$csv = Join-Path $Out 'watch.csv'; $ev = Join-Path $Out 'watch-events.txt'; Remove-Item $csv,$ev -ErrorAction SilentlyContinue
$ncpu = [Environment]::ProcessorCount
$tz = @(); $cat = New-Object System.Diagnostics.PerformanceCounterCategory('Thermal Zone Information'); foreach ($i in $cat.GetInstanceNames()) { $c = New-Object System.Diagnostics.PerformanceCounter('Thermal Zone Information','Temperature',$i,$true); [void]$c.NextValue(); $tz += $c }
$pt = New-Object System.Diagnostics.PerformanceCounter('Processor','% Processor Time','_Total'); [void]$pt.NextValue()
$pu = New-Object System.Diagnostics.PerformanceCounter('Processor Information','% Processor Utility','_Total'); [void]$pu.NextValue()
$kt = New-Object System.Diagnostics.PerformanceCounter('Processor','% Privileged Time','_Total'); [void]$kt.NextValue()
$it = New-Object System.Diagnostics.PerformanceCounter('Processor','% Interrupt Time','_Total'); [void]$it.NextValue()
$dp = New-Object System.Diagnostics.PerformanceCounter('Processor','% DPC Time','_Total'); [void]$dp.NextValue()
'time,tempC,zone,cpu_time_pct,cpu_utility_pct,privileged_pct,interrupt_pct,dpc_pct,top5,gpu_pct' | Set-Content $csv
('watch start, {0} s, zones: {1}' -f $Seconds, (($tz | % { $_.InstanceName }) -join ';')) | Set-Content $ev
$prev = @{}; $lastT = Get-Date; $top = ''; $gpu = ''; $hist = New-Object System.Collections.Generic.Queue[object]
for ($n = 0; $n -lt $Seconds; $n++) {
  $t0 = Get-Date
  $bv = 0; $bz = ''; foreach ($c in $tz) { $v = $c.NextValue(); if ($v -gt $bv) { $bv = $v; $bz = $c.InstanceName } }; $tc = [int][math]::Round($bv - 273.15)
  if ($n % 2 -eq 0) { $now = Get-Date; $dt = [math]::Max(0.5, ($now - $lastT).TotalSeconds); $cur = @{}; $rows = @()
    Get-Process | ForEach-Object { try { $cs = $_.TotalProcessorTime.TotalSeconds } catch { return }; $k = "$($_.Id)"; $cur[$k] = $cs; if ($prev.ContainsKey($k)) { $rows += [pscustomobject]@{ n = $_.ProcessName; v = 100 * ($cs - $prev[$k]) / ($dt * $ncpu) } } }
    $prev = $cur; $lastT = $now; $top = (($rows | Sort-Object v -Descending | Select-Object -First 5 | ForEach-Object { '{0}={1:N1}' -f $_.n, $_.v }) -join ';') }
  if ($n % 5 -eq 0) { try { $gpu = [math]::Round(((Get-Counter '\GPU Engine(*)\Utilization Percentage' -ErrorAction Stop).CounterSamples | Measure-Object CookedValue -Sum).Sum, 1) } catch { $gpu = '' } }
  $line = '{0},{1},{2},{3:N1},{4:N1},{5:N1},{6:N2},{7:N2},"{8}",{9}' -f (Get-Date -Format 'HH:mm:ss'), $tc, $bz, $pt.NextValue(), $pu.NextValue(), $kt.NextValue(), $it.NextValue(), $dp.NextValue(), $top, $gpu
  Add-Content $csv $line
  $hist.Enqueue(@($n, $tc)); while ($hist.Count -gt 6) { [void]$hist.Dequeue() }
  $old = $hist.Peek()[1]
  if (($tc - $old) -ge 10 -or $tc -ge 85) { ('{0} JUMP/HOT: {1} C (was {2} C 5 s ago); {3}' -f (Get-Date -Format 'HH:mm:ss'), $tc, $old, $top) | Add-Content $ev }
  $sl = 1000 - ((Get-Date) - $t0).TotalMilliseconds; if ($sl -gt 20) { Start-Sleep -Milliseconds ([int]$sl) }
}
'watch end' | Add-Content $ev

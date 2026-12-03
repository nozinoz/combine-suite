# light.ps1 (v2, 27 Nov): the lightest reader. ONE persistent PerformanceCounter per value (created once, NextValue() per sample, disposed at the end), a sample every 5 s for 5 minutes: thermal zone temperature, processor frequency, % of maximum frequency. Nothing else (no Get-Counter, no process list, no GPU, no WMI).
param([string]$Out = 'C:\HvTest\int58\watch', [int]$Samples = 60)
New-Item -ItemType Directory -Force $Out | Out-Null
$csv = Join-Path $Out 'light.csv'; 'time,zone,tempC,freq_mhz,perf_pct' | Set-Content $csv
$tzc = @(); try { $cat = New-Object System.Diagnostics.PerformanceCounterCategory('Thermal Zone Information'); foreach ($i in $cat.GetInstanceNames()) { $c = New-Object System.Diagnostics.PerformanceCounter('Thermal Zone Information', 'Temperature', $i, $true); [void]$c.NextValue(); $tzc += $c } } catch { }
function New-LightCounter($cat, $name, $inst) { try { $c = New-Object System.Diagnostics.PerformanceCounter($cat, $name, $inst, $true); [void]$c.NextValue(); return $c } catch { return $null } }
$cFreq = New-LightCounter 'Processor Information' 'Processor Frequency' '_Total'
$cPerf = New-LightCounter 'Processor Information' '% Processor Performance' '_Total'
for ($n = 0; $n -lt $Samples; $n++) {
  $t0 = Get-Date
  try {
    $bv = 0; $bn = ''; foreach ($c in $tzc) { $v = $c.NextValue(); if ($v -gt $bv) { $bv = $v; $bn = $c.InstanceName } }
    $f = if ($cFreq) { $cFreq.NextValue() } else { 0 }; $p = if ($cPerf) { $cPerf.NextValue() } else { 0 }
    '{0},{1},{2},{3},{4}' -f (Get-Date -Format 'HH:mm:ss'), $bn, [math]::Round($bv - 273.15), [math]::Round($f), [math]::Round($p) | Add-Content $csv
  } catch { ('{0},error,,,' -f (Get-Date -Format 'HH:mm:ss')) | Add-Content $csv }
  $sl = 5000 - ((Get-Date) - $t0).TotalMilliseconds; if ($sl -gt 20) { Start-Sleep -Milliseconds ([int]$sl) }
}
foreach ($c in (@($tzc) + @($cFreq, $cPerf))) { if ($c) { try { $c.Dispose() } catch { } } }

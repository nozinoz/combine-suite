# clock-dump.ps1: read-only. (1) every log line with heat/clock/MHz fields (heat_sample, heat_guard, heat_slope, ...) in -From..-To, verbatim; (2) per-second cpu_c and heat_level in -SecFrom..-SecTo; (3) hvmon samp.csv rows (CPU clock column freq_mhz, performance_pct, zone temp) in -HvFrom..-HvTo.
param([string]$Dir = 'C:\HvTest\int62\data\Harvesta\logs', [string]$Name = '', [string]$From = '', [string]$To = '', [string]$SecFrom = '', [string]$SecTo = '', [string]$Samp = '', [string]$HvFrom = '', [string]$HvTo = '')
$f = if ($Name) { Get-Item (Join-Path $Dir $Name) } else { Get-ChildItem $Dir -Filter 'health-*.jsonl' | Sort-Object LastWriteTime | Select-Object -Last 1 }
$fs = [System.IO.File]::Open($f.FullName, 'Open', 'Read', 'ReadWrite'); $sr = New-Object System.IO.StreamReader($fs); $all = $sr.ReadToEnd(); $sr.Close(); $fs.Close()
$lines = $all -split "`n" | Where-Object { $_ }
'file ' + $f.Name
'--- log lines with heat/clock/MHz fields {0}..{1} (verbatim)' -f $From, $To
foreach ($l in $lines) { if ($l -match '"event"' -and $l -match 'heat|MHz|clock' -and $l -notmatch 'script_state') { $hm = $l.Substring(17, 8); if ($hm -ge $From -and $hm -le $To) { $l.TrimEnd() } } }
'--- per-second cpu_c heat_level {0}..{1}' -f $SecFrom, $SecTo
foreach ($l in $lines) { if ($l -match '"uptime_s"') { try { $j = $l | ConvertFrom-Json } catch { continue }; $hm = $j.t.Substring(11); if ($hm -ge $SecFrom -and $hm -le $SecTo) { '{0} cpu_c {1} heat_level {2}' -f $hm, $j.cpu_c, $j.heat_level } } }
if ($Samp) {
  '--- hvmon samp.csv {0}..{1} (columns: time,elapsed_s,tempC,zone,state,harvesta_cpu_pct,total_cpu_pct,privileged_pct,dpc_pct,interrupt_pct,performance_pct,freq_mhz,top5_cpu_pct,gpu_sum_pct)' -f $HvFrom, $HvTo
  Get-Content $Samp | ForEach-Object { $t = ($_ -split ',')[0]; if ($t -ge $HvFrom -and $t -le $HvTo) { $_ } }
}

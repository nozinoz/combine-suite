# health-events.ps1: read-only. Newest health log: prints every event line EXCEPT routine ones (script_state, ui_fps, soak_tick, heat_sample, heat_slope, loops) and the per-second rows.
# -Seconds N: also prints the per-second rows (callbacks, late, gaps, xruns, stalls) between -From and -To (HH:mm:ss) as compact "time cb late gaps xruns stalls".
param([string]$Dir = 'C:\HvTest\int62\data\Harvesta\logs', [string]$Skip = 'script_state|ui_fps|soak_tick|heat_sample|heat_slope|"event":"loops"', [string]$From = '', [string]$To = '')
$f = Get-ChildItem $Dir -Filter 'health-*.jsonl' | Sort-Object LastWriteTime | Select-Object -Last 1
'file {0} {1} bytes written {2}; now {3}' -f $f.FullName, $f.Length, $f.LastWriteTime.ToString('HH:mm:ss'), (Get-Date -Format 'HH:mm:ss')
$fs = [System.IO.File]::Open($f.FullName, 'Open', 'Read', 'ReadWrite'); $sr = New-Object System.IO.StreamReader($fs); $all = $sr.ReadToEnd(); $sr.Close(); $fs.Close()
$lines = $all -split "`n" | Where-Object { $_ }
'lines ' + $lines.Count
'--- event lines (routine ones skipped)'
$lines | Where-Object { $_ -match '"event"' -and $_ -notmatch $Skip } | ForEach-Object { $_.Substring(0, [math]::Min(420, $_.Length)) }
if ($From) {
  '--- per-second rows {0}..{1}: time dcallbacks late gaps xruns stalls connected' -f $From, $To
  $prev = $null
  foreach ($l in $lines) { if ($l -match '"uptime_s"') { try { $j = $l | ConvertFrom-Json } catch { continue }; $hm = $j.t.Substring(11); $d = if ($prev -ne $null) { $j.callbacks - $prev } else { 0 }; $prev = $j.callbacks; if ($hm -ge $From -and $hm -le $To) { '{0} {1} {2} {3} {4} {5} {6}' -f $hm, $d, $j.late, $j.gaps, $j.xruns, $j.stalls, $j.connected } } }
}

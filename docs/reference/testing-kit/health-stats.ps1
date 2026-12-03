# health-stats.ps1: read-only. Stats of the newest health log between -From and -To (HH:mm:ss), optionally split at -SplitAt.
# Per-second rows: callbacks/s, late, gaps, xruns (sums), stalls (first/last), cb_max_ms p50/p95/max, cb_mean_ms mean, rss_mb max, cpu_c max; plus the ui_fps events and callback_marks/loop_keylock/heat_guard lines in the window.
param([string]$Dir = 'C:\HvTest\int62\data\Harvesta\logs', [string]$From = '00:00:00', [string]$To = '23:59:59', [string]$SplitAt = '', [string]$Name = '')
$f = if ($Name) { Get-Item (Join-Path $Dir $Name) } else { Get-ChildItem $Dir -Filter 'health-*.jsonl' | Sort-Object LastWriteTime | Select-Object -Last 1 }
$fs = [System.IO.File]::Open($f.FullName, 'Open', 'Read', 'ReadWrite'); $sr = New-Object System.IO.StreamReader($fs); $all = $sr.ReadToEnd(); $sr.Close(); $fs.Close()
$lines = $all -split "`n" | Where-Object { $_ }
'file ' + $f.FullName
function Pct($a, $p) { if (-not $a.Count) { return 'n/a' }; $s = $a | Sort-Object; $i = [math]::Min($s.Count - 1, [math]::Ceiling($p / 100 * $s.Count) - 1); return $s[[math]::Max(0, $i)] }
$rows = @(); $prev = $null
foreach ($l in $lines) { if ($l -match '"uptime_s"') { try { $j = $l | ConvertFrom-Json } catch { continue }; $hm = $j.t.Substring(11); $d = if ($prev -ne $null) { $j.callbacks - $prev } else { $null }; $prev = $j.callbacks; if ($hm -ge $From -and $hm -le $To) { $rows += [pscustomobject]@{ hm = $hm; d = $d; late = $j.late_1s; gaps = $j.gaps; xr = $j.xruns; st = $j.stalls; cbmax = [double]$j.cb_max_ms; cbmean = [double]$j.cb_mean_ms; rss = [double]$j.rss_mb; c = $j.cpu_c; lateT = $j.late } } } }
function Stat($name, $r) {
  if (-not $r.Count) { "$name : no rows"; return }
  $d = @($r | Where-Object { $_.d -ne $null } | ForEach-Object { $_.d })
  '   rss_mb first {0} last {1}' -f $r[0].rss, $r[-1].rss
  '   seconds with cb_max over 4 ms: {0} of {1}; over 5.3 ms (half period): {2}' -f @($r | Where-Object { $_.cbmax -gt 4 }).Count, $r.Count, @($r | Where-Object { $_.cbmax -gt 5.335 }).Count
  '{0}: {1} s ({2}..{3}); callbacks/s min {4} median {5} max {6}; late(cum last-first) {7}; gaps(last) {8}; xruns(last) {9}; stalls {10}->{11}; cb_max_ms p50 {12} p95 {13} max {14}; cb_mean_ms mean {15:N3}; rss_mb max {16}; cpu_c max {17}' -f $name, $r.Count, $r[0].hm, $r[-1].hm, ($d | Measure-Object -Minimum).Minimum, (Pct $d 50), ($d | Measure-Object -Maximum).Maximum, ($r[-1].lateT - $r[0].lateT), $r[-1].gaps, $r[-1].xr, $r[0].st, $r[-1].st, (Pct @($r | % { $_.cbmax }) 50), (Pct @($r | % { $_.cbmax }) 95), ($r | % { $_.cbmax } | Measure-Object -Maximum).Maximum, ($r | % { $_.cbmean } | Measure-Object -Average).Average, ($r | % { $_.rss } | Measure-Object -Maximum).Maximum, ($r | % { $_.c } | Measure-Object -Maximum).Maximum
}
Stat 'ALL' $rows
if ($SplitAt) { Stat ('BEFORE ' + $SplitAt) @($rows | Where-Object { $_.hm -lt $SplitAt }); Stat ('FROM ' + $SplitAt) @($rows | Where-Object { $_.hm -ge $SplitAt }) }
'--- selected events in the window'
$lines | Where-Object { $_ -match 'ui_fps|callback_marks|loop_keylock|count limit|heat_guard|heat_slope|stream_gap|device_stalled|frame_gap|surface|display_back|close_reason|tempo_master' } | Where-Object { $_.Substring(6, 19).Substring(11) -ge $From -and $_.Substring(6, 19).Substring(11) -le $To } | ForEach-Object { $_.Substring(0, [math]::Min(300, $_.Length)) }

# heat-minutes.ps1: read-only. From an hvmon samp.csv: time-weighted seconds at or above 85, 90 and 93 C, peak and time, sample count, last row. Weighted by the gap to the next row (max 5 s per row).
param([string]$Samp)
$rows = @(Import-Csv $Samp)
$a85 = 0.0; $a90 = 0.0; $a93 = 0.0; $peak = 0; $pt = ''
for ($i = 0; $i -lt $rows.Count; $i++) {
  $t = [int]$rows[$i].tempC; $dt = if ($i + 1 -lt $rows.Count) { [math]::Min(5, [double]$rows[$i + 1].elapsed_s - [double]$rows[$i].elapsed_s) } else { 1 }
  if ($t -gt 120) { continue }; if ($t -ge 85) { $a85 += $dt }; if ($t -ge 90) { $a90 += $dt }; if ($t -ge 93) { $a93 += $dt }
  if ($t -gt $peak) { $peak = $t; $pt = $rows[$i].time }
}
'rows {0}; first {1}; last {2}; peak {3} C at {4}; seconds at or above 85 C {5}; 90 C {6}; 93 C {7}' -f $rows.Count, $rows[0].time, $rows[-1].time, $peak, $pt, $a85, $a90, $a93

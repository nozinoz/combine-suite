# Mini PC tester: CPU time spent per process between two procsnap CSVs (same Id + same StartTime = same process; new processes count their whole CPU time). Prints the top N by CPU seconds plus new/gone counts. Read-only.
param([Parameter(Mandatory)][string]$Before, [Parameter(Mandatory)][string]$After, [int]$Top = 15, [string]$Out = '')
$b = @{}; Import-Csv $Before | ForEach-Object { $b["$($_.Id)|$($_.StartTime)"] = $_ }
$a = @(Import-Csv $After)
$secs = ([datetime]$a[0].Snapshot - [datetime](Import-Csv $Before | Select-Object -First 1).Snapshot).TotalSeconds
$rows = foreach ($p in $a) {
  $k = "$($p.Id)|$($p.StartTime)"; $old = $b[$k]
  $c1 = if ($p.CpuSec -ne '') { [double]$p.CpuSec } else { 0 }
  $c0 = if ($old -and $old.CpuSec -ne '') { [double]$old.CpuSec } else { 0 }
  [pscustomobject]@{ Name = $p.Name; Id = $p.Id; New = [bool](-not $old); CpuDeltaSec = [math]::Round($c1 - $c0, 2); WorkingSetMB = $p.WorkingSetMB }
}
$text = @("interval $([math]::Round($secs)) s; processes before $($b.Count), after $($a.Count); new $(@($rows | Where-Object New).Count); gone $(@($b.Keys | Where-Object { $k = $_; -not ($a | Where-Object { "$($_.Id)|$($_.StartTime)" -eq $k }) }).Count)")
$text += ($rows | Sort-Object CpuDeltaSec -Descending | Select-Object -First $Top | Format-Table -AutoSize | Out-String)
$text
if ($Out) { $text | Set-Content $Out -Encoding UTF8 }

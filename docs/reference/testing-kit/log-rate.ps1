# log-rate.ps1: read-only. Size and MB/h of every health log in the folder (size / (last row time - first row time)).
param([string]$Dir = 'C:\HvTest\int62\data\Harvesta\logs')
foreach ($f in (Get-ChildItem $Dir -Filter 'health-*.jsonl' | Sort-Object Name)) {
  $fs = [System.IO.File]::Open($f.FullName, 'Open', 'Read', 'ReadWrite'); $sr = New-Object System.IO.StreamReader($fs); $all = $sr.ReadToEnd(); $sr.Close(); $fs.Close()
  $ls = $all -split "`n" | Where-Object { $_ }; $t0 = [datetime]($ls[0] | ConvertFrom-Json).t; $t1 = [datetime](($ls[-1]) | ConvertFrom-Json).t
  $h = ($t1 - $t0).TotalHours; $mb = $all.Length / 1MB
  '{0} lines {1} size {2:N2} MB over {3:N1} min = {4:N2} MB/h' -f $f.Name, $ls.Count, $mb, ($h * 60), $(if ($h -gt 0) { $mb / $h } else { 0 })
}

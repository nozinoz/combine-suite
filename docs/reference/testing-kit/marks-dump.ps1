# marks-dump.ps1: read-only. ALL callback_marks lines (verbatim with time) of a health log, then per-second cb_max_ms, cb_mean_ms, callbacks for -From..-To (HH:mm:ss).
param([string]$Dir = 'C:\HvTest\int62\data\Harvesta\logs', [string]$Name = '', [string]$From = '', [string]$To = '')
$f = if ($Name) { Get-Item (Join-Path $Dir $Name) } else { Get-ChildItem $Dir -Filter 'health-*.jsonl' | Sort-Object LastWriteTime | Select-Object -Last 1 }
$fs = [System.IO.File]::Open($f.FullName, 'Open', 'Read', 'ReadWrite'); $sr = New-Object System.IO.StreamReader($fs); $all = $sr.ReadToEnd(); $sr.Close(); $fs.Close()
$lines = $all -split "`n" | Where-Object { $_ }
'file ' + $f.Name
'--- callback_marks lines (verbatim)'
$lines | Where-Object { $_ -match '"event":"callback_marks"' } | ForEach-Object { $_.TrimEnd() }
if ($From) {
  '--- per-second {0}..{1}: time cb_max_ms cb_mean_ms callbacks_cum late_1s' -f $From, $To
  foreach ($l in $lines) { if ($l -match '"uptime_s"') { try { $j = $l | ConvertFrom-Json } catch { continue }; $hm = $j.t.Substring(11); if ($hm -ge $From -and $hm -le $To) { '{0} {1} {2} {3} {4}' -f $hm, $j.cb_max_ms, $j.cb_mean_ms, $j.callbacks, $j.late_1s } } }
}

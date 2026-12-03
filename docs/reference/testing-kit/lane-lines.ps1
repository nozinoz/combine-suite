# lane-lines.ps1: read-only. From a health log: the script_state event just before -At (HH:mm:ss) and the first -After events after it (full text), plus tempo_master, loop_keylock, callback_marks lines within 10 s after -At, and any "not written" line.
param([string]$Dir = 'C:\HvTest\int62\data\Harvesta\logs', [string]$Name = '', [string]$At = '', [int]$After = 2)
$f = if ($Name) { Get-Item (Join-Path $Dir $Name) } else { Get-ChildItem $Dir -Filter 'health-*.jsonl' | Sort-Object LastWriteTime | Select-Object -Last 1 }
$fs = [System.IO.File]::Open($f.FullName, 'Open', 'Read', 'ReadWrite'); $sr = New-Object System.IO.StreamReader($fs); $all = $sr.ReadToEnd(); $sr.Close(); $fs.Close()
$ev = @(); foreach ($l in ($all -split "`n" | Where-Object { $_ -match '"event"' })) { try { $ev += ($l | ConvertFrom-Json) } catch { } }
'file ' + $f.Name + ' ; tempo/limit/keylock/marks/not-written lines:'
foreach ($e in $ev) { $hm = $e.t.Substring(11); if ($e.event -match 'tempo_master|loop_keylock' -or $e.detail -match 'not written') { '{0} {1}: {2}' -f $hm, $e.event, $e.detail } }
$ss = @($ev | Where-Object { $_.event -eq 'script_state' })
$before = @($ss | Where-Object { $_.t.Substring(11) -lt $At }) | Select-Object -Last 1
$aft = @($ss | Where-Object { $_.t.Substring(11) -ge $At }) | Select-Object -First $After
'--- LAST script_state BEFORE ' + $At
if ($before) { '{0}: {1}' -f $before.t.Substring(11), $before.detail }
'--- FIRST {0} script_state AFTER {1}' -f $After, $At
foreach ($a in $aft) { '{0}: {1}' -f $a.t.Substring(11), $a.detail }
'--- callback_marks within 10 s after ' + $At
foreach ($e in $ev) { if ($e.event -eq 'callback_marks') { $hm = $e.t.Substring(11); if ($hm -ge $At -and ([datetime]$e.t - [datetime]('2000-01-01T' + $At) -ne $null)) { '{0}: {1}' -f $hm, $e.detail } } }

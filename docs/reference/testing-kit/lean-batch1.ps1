# lean-batch1.ps1 (25 Nov): BATCH 1 of the user's "nothing running in the background" request, approved item by item. ONE process. Nothing is deleted or uninstalled; a service is never stopped by force.
#   Default = PLAN ONLY (dry run): writes the snapshot and prints each intended change with "WOULD ...". Add -Apply to make the changes.
#   Always: snapshot of every item BEFORE (batch1-before.csv), a generated restore-batch1.ps1 that puts each item back to exactly that state, then (with -Apply) batch1-after.csv and a diff.
#   Stops at the first item that is refused or not as expected (report it, do not improvise).
# Items (Strategy / user list): services LenovoVantageService, LenovoSmartStandby, SmartSenseAddin -> Manual;
#   tasks DISABLED: every task under \Lenovo\Vantage\Schedule\, \Lenovo\Vantage\Lenovo.Vantage.ServiceMaintainance, \Lenovo\Lenovo Service Bridge\<logon task>, \TVT\TVSUUpdateTask, \TVT\TVSUUpdateTask_UserLogOn, \Lenovo\SmartStandby\Daily analysis.
#   \Lenovo\SmartStandby\Uninstall Monitor is part of the uninstaller: left alone and reported. NOT touched: LITSSVC, IBMPMSVC, Power Manager Background monitor, TPHKLOAD, DPRSrv, SynTPEnhService, Dolby, LPlatSvc, LenovoBrightCtrl, SUService, anything Microsoft/Intel/NI/audio/USB/network/OpenSSH/ours.
param([string]$Out = 'C:\HvTest\lean', [switch]$Apply, [switch]$KeepBefore, [string]$TaskRoot = '', [string[]]$ServiceNames = @('LenovoVantageService', 'LenovoSmartStandby', 'SmartSenseAddin'))
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Out | Out-Null
$before = Join-Path $Out 'batch1-before.csv'; $after = Join-Path $Out 'batch1-after.csv'; $restore = Join-Path $Out 'restore-batch1.ps1'; $log = Join-Path $Out 'batch1-log.txt'
function Say($m) { $l = ('{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m); $l; Add-Content $log $l }
Remove-Item $log -ErrorAction SilentlyContinue
# ---- the item list (tasks are looked up live so a count that differs from the inventory is visible)
$taskItems = New-Object System.Collections.Generic.List[object]
function AddTasks($path, $namePattern) { Get-ScheduledTask -TaskPath $path -ErrorAction SilentlyContinue | Where-Object { $_.TaskName -match $namePattern } | ForEach-Object { $taskItems.Add($_) } }
if ($TaskRoot) { # dry-run on the mini PC against a throwaway task folder
  AddTasks $TaskRoot '.*'
} else {
  AddTasks '\Lenovo\Vantage\Schedule\' '.*'
  AddTasks '\Lenovo\Vantage\' '^Lenovo\.Vantage\.ServiceMaintainance$'
  AddTasks '\Lenovo\Lenovo Service Bridge\' '.*'
  AddTasks '\TVT\' '^TVSUUpdateTask(_UserLogOn)?$'
  AddTasks '\Lenovo\SmartStandby\' '^Daily analysis$'
}
$uninstall = @(Get-ScheduledTask -TaskPath '\Lenovo\SmartStandby\' -ErrorAction SilentlyContinue | Where-Object { $_.TaskName -eq 'Uninstall Monitor' })
Say ("tasks found for the change: {0}; under \Lenovo\Vantage\Schedule\: {1}; Uninstall Monitor present (left alone): {2}" -f $taskItems.Count, @($taskItems | Where-Object { $_.TaskPath -eq '\Lenovo\Vantage\Schedule\' }).Count, $uninstall.Count)
# ---- snapshot BEFORE
function SvcState($n) { $s = Get-CimInstance Win32_Service -Filter "Name='$n'"; if (-not $s) { return $null }; $k = "HKLM:\SYSTEM\CurrentControlSet\Services\$n"; $d = (Get-ItemProperty $k -Name DelayedAutostart -ErrorAction SilentlyContinue).DelayedAutostart; $trig = Test-Path "$k\TriggerInfo"
  [pscustomobject]@{ kind = 'service'; name = $n; path = ''; start_type = $s.StartMode; delayed = [int]($d -eq 1); has_trigger = [int]$trig; state = $s.State; enabled = '' } }
function TaskState($t) { $x = Get-ScheduledTask -TaskPath $t.TaskPath -TaskName $t.TaskName -ErrorAction SilentlyContinue; if (-not $x) { return $null }
  [pscustomobject]@{ kind = 'task'; name = $t.TaskName; path = $t.TaskPath; start_type = ''; delayed = ''; has_trigger = (@($x.Triggers).Count); state = [string]$x.State; enabled = [int]$x.Settings.Enabled } }
function Snapshot() { $r = @(); foreach ($n in $ServiceNames) { $s = SvcState $n; if ($s) { $r += $s } else { Say "NOT FOUND: service $n" } }; foreach ($t in $taskItems) { $r += (TaskState $t) }; return $r }
$snap = Snapshot
if ($KeepBefore -and (Test-Path $before)) { Say "snapshot before: KEPT the original ($before); not overwritten" } else { $snap | Export-Csv $before -NoTypeInformation -Encoding UTF8; Say ("snapshot before: {0} items -> {1}" -f $snap.Count, $before) }
# ---- the restore script (reads batch1-before.csv, puts each item back exactly)
@'
# restore-batch1.ps1: puts every item of lean-batch1 back to the state in batch1-before.csv (start type incl. delayed, running or not; task enabled or disabled). Run with -WhatIfOnly to list what it would do.
param([string]$Csv = 'C:\HvTest\lean\batch1-before.csv', [switch]$WhatIfOnly)
$rows = Import-Csv $Csv
foreach ($r in $rows) {
  if ($r.kind -eq 'service') {
    $mode = switch ($r.start_type) { 'Auto' { if ($r.delayed -eq '1') { 'delayed-auto' } else { 'auto' } } 'Manual' { 'demand' } 'Disabled' { 'disabled' } default { 'demand' } }
    "service $($r.name): start type -> $mode; was $($r.state)"
    if (-not $WhatIfOnly) { & sc.exe config $r.name start= $mode | Out-Null; if ($r.state -eq 'Running') { Start-Service -Name $r.name -ErrorAction SilentlyContinue } }
  } elseif ($r.kind -eq 'task') {
    $want = if ($r.enabled -eq '1') { 'enabled' } else { 'disabled' }
    "task $($r.path)$($r.name): -> $want"
    if (-not $WhatIfOnly) { if ($r.enabled -eq '1') { Enable-ScheduledTask -TaskPath $r.path -TaskName $r.name | Out-Null } else { Disable-ScheduledTask -TaskPath $r.path -TaskName $r.name | Out-Null } }
  }
}
'restore done'
'@ | Set-Content $restore
Say "restore script written: $restore"
# ---- the changes (or the plan)
$stop = $false
foreach ($n in $ServiceNames) {
  $s = SvcState $n; if (-not $s) { continue }
  if ($s.start_type -eq 'Manual') { Say "service ${n}: already Manual"; continue }
  if (-not $Apply) { Say "WOULD set service $n start type $($s.start_type)$(if ($s.delayed) { ' (delayed)' }) -> Manual; WOULD try a normal stop if it is running ($($s.state))"; continue }
  & sc.exe config $n start= demand | Out-Null
  $chk = SvcState $n
  if ($chk.start_type -ne 'Manual') { Say "REFUSED/FAILED at service ${n}: start type is $($chk.start_type) after the change. STOPPING."; $stop = $true; break }
  Say "service ${n}: start type set to Manual"
  if ($s.state -eq 'Running') { try { Stop-Service -Name $n -ErrorAction Stop; $w = 0; while ((Get-Service $n).Status -ne 'Stopped' -and $w -lt 20) { Start-Sleep 1; $w++ }; Say "service ${n}: $((Get-Service $n).Status) after a normal stop" } catch { Say "service ${n}: left running (did not stop cleanly: $($_.Exception.Message)); it stays until the next boot" } }
}
if (-not $stop) { foreach ($t in $taskItems) {
  $s = TaskState $t; if (-not $s) { continue }
  if ($s.enabled -eq 0) { Say "task $($t.TaskPath)$($t.TaskName): already disabled"; continue }
  if (-not $Apply) { Say "WOULD disable task $($t.TaskPath)$($t.TaskName) ($($s.state))"; continue }
  try { Disable-ScheduledTask -TaskPath $t.TaskPath -TaskName $t.TaskName -ErrorAction Stop | Out-Null } catch { Say "REFUSED at task $($t.TaskPath)$($t.TaskName): $($_.Exception.Message). STOPPING."; $stop = $true; break }
  $chk = TaskState $t; if ($chk.enabled -ne 0) { Say "FAILED at task $($t.TaskPath)$($t.TaskName): still enabled. STOPPING."; $stop = $true; break }
  Say "task $($t.TaskPath)$($t.TaskName): disabled"
} }
if ($uninstall.Count) { Say "left alone: $($uninstall[0].TaskPath)$($uninstall[0].TaskName) (part of the uninstaller)" }
# ---- AFTER and the diff
if ($Apply) {
  Snapshot | Export-Csv $after -NoTypeInformation -Encoding UTF8
  Say ("snapshot after: -> {0}" -f $after)
  $b = Import-Csv $before; $a = Import-Csv $after; $k = { param($r) "$($r.kind)|$($r.path)|$($r.name)" }
  foreach ($r in $b) { $m = $a | Where-Object { (& $k $_) -eq (& $k $r) } | Select-Object -First 1; if ($m -and ($m.start_type -ne $r.start_type -or $m.enabled -ne $r.enabled -or $m.state -ne $r.state)) { Say ("DIFF {0} {1}{2}: start_type {3} -> {4}; enabled {5} -> {6}; state {7} -> {8}" -f $r.kind, $r.path, $r.name, $r.start_type, $m.start_type, $r.enabled, $m.enabled, $r.state, $m.state) } }
}
Say $(if ($stop) { 'STOPPED EARLY: see the line above' } else { 'done' })

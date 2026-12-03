# start-session.ps1 (25 Nov): ONE session: KeepAwake FIRST (our own existing task, changes no Windows setting), prove a request is held, then observe.ps1 (power state as found, tracer with snapshots, Lenovo read-back).
param([string]$Dir = 'C:\HvTest\trace', [int]$Seconds = 1800)
$log = Join-Path $Dir 'start-session.txt'
function Say($m) { ('{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m) | Add-Content $log }
Remove-Item $log -ErrorAction SilentlyContinue
$before = (powercfg /requests) -join ' | '
Say ('requests BEFORE KeepAwake: ' + $before)
Start-ScheduledTask -TaskPath '\Harvesta\' -TaskName 'KeepAwake'
Start-Sleep 4
$t = Get-ScheduledTask -TaskPath '\Harvesta\' -TaskName 'KeepAwake'; Say ('KeepAwake task state: ' + $t.State)
$after = (powercfg /requests) -join ' | '
Say ('requests AFTER KeepAwake: ' + $after)
$ka = Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -match 'KeepAwake|keep-awake|keepawake' } | ForEach-Object { 'pid {0} {1} cpu-s {2}' -f $_.ProcessId, $_.Name, $(try { [math]::Round((Get-Process -Id $_.ProcessId).TotalProcessorTime.TotalSeconds, 2) } catch { '?' }) }
Say ('KeepAwake processes: ' + ($ka -join '; '))
& (Join-Path $Dir 'observe.ps1') -Dir $Dir -Seconds $Seconds
Say 'start-session end'

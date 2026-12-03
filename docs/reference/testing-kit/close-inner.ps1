# close-inner.ps1: plain close of the process whose PID is in Base\owned.pid ONLY; must run in the user's session to reach its window (close-own.ps1 arranges that).
param([string]$Base = 'C:\HvTest\int54', [string]$ProcName = 'harvesta_pro')
$pidFile = Join-Path $Base 'owned.pid'; $res = Join-Path $Base 'close-result.txt'
if (-not (Test-Path $pidFile)) { 'no owned.pid: nothing closed' | Set-Content $res; exit 0 }
$id = [int](Get-Content $pidFile | Select-Object -First 1)
$q = Get-Process -Id $id -ErrorAction SilentlyContinue
if ($q -and $q.ProcessName -eq $ProcName) { $sent = $q.CloseMainWindow(); Start-Sleep 10; $q.Refresh(); "closed=$($q.HasExited) pid=$id (close request sent: $sent, session $($q.SessionId))" | Set-Content $res } else { "pid $id not running: nothing closed" | Set-Content $res }

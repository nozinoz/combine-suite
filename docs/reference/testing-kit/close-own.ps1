# close-own.ps1 (v2, 25 Nov): plain close of the app recorded in owned.pid ONLY (by PID). From an ssh shell (session 0) the close request is sent from inside the user's session through an interactive one-shot task, because a window of another session cannot be closed from session 0.
param([string]$Base = 'C:\HvTest\int54', [string]$ProcName = 'harvesta_pro', [switch]$ForceTask)
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
. (Join-Path $here 'session-lib.ps1')
$inner = Join-Path $here 'close-inner.ps1'; $res = Join-Path $Base 'close-result.txt'
$exp = Get-UserExplorer
if ((-not $exp) -or ((Get-Process -Id $PID).SessionId -eq $exp.SessionId -and -not $ForceTask)) { & $inner -Base $Base -ProcName $ProcName }
else { Remove-Item $res -ErrorAction SilentlyContinue; $r = Invoke-InUserSession -Name 'close-own' -Script $inner -ScriptArgs "-Base `"$Base`" -ProcName $ProcName" -TimeoutSec 60; if (Test-Path $res) { Add-Content $res "(closed through an interactive task: $r)" } else { "NO RESULT from the interactive close task: $r" | Set-Content $res } }

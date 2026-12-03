# session-lib.ps1 (25 Nov): helpers so that the test app is started and closed INSIDE the signed-in user's interactive session (session 1), never from an ssh shell (session 0, no desktop: the app panics with "Surface::configure: Invalid surface").
# Dot-source it: . .\session-lib.ps1
$script:HvTaskPath = if ($env:HV_TASKPATH) { $env:HV_TASKPATH } else { '\Harvesta\' }
function Get-UserExplorer {
  # the signed-in user's explorer.exe (earliest start); $null if nobody is signed in
  Get-Process explorer -ErrorAction SilentlyContinue | Sort-Object StartTime | Select-Object -First 1
}
function Get-ExplorerOwner($proc) {
  $o = Invoke-CimMethod -InputObject (Get-CimInstance Win32_Process -Filter "ProcessId=$($proc.Id)") -MethodName GetOwner -ErrorAction SilentlyContinue
  if ($o -and $o.User) { return ('{0}\{1}' -f $o.Domain, $o.User) } else { return $null }
}
function Invoke-InUserSession {
  # runs powershell -File $Script <args> as a one-shot INTERACTIVE scheduled task of the explorer's owner (normal priority 4); waits for it to finish; removes the task.
  param([string]$Name, [string]$Script, [string]$ScriptArgs = '', [int]$TimeoutSec = 90)
  $exp = Get-UserExplorer; if (-not $exp) { return 'REFUSED: no signed-in user (no explorer.exe)' }
  $user = Get-ExplorerOwner $exp; if (-not $user) { return 'REFUSED: cannot read the owner of explorer.exe' }
  try { Unregister-ScheduledTask -TaskPath $script:HvTaskPath -TaskName $Name -Confirm:$false -ErrorAction Stop } catch { }
  $pr = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive
  $ac = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument ("--headless powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$Script`" $ScriptArgs")
  $st = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Minutes 10) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
  $st.Priority = 4
  Register-ScheduledTask -TaskPath $script:HvTaskPath -TaskName $Name -Principal $pr -Action $ac -Settings $st | Out-Null
  Start-ScheduledTask -TaskPath $script:HvTaskPath -TaskName $Name
  # v3 (27 Nov, HV-240): poll every 15 s, not every 1 s (Get-ScheduledTask is a CIM query: per-second polling heated the idle Yoga). One sleep of $PollSec; the poll interval is also reported in the return string.
  $PollSec = 15; $t0 = Get-Date; Start-Sleep 2
  while (((Get-Date) - $t0).TotalSeconds -lt $TimeoutSec) { $s = (Get-ScheduledTask -TaskPath $script:HvTaskPath -TaskName $Name -ErrorAction SilentlyContinue).State; if ($s -ne 'Running') { break }; $left = $TimeoutSec - ((Get-Date) - $t0).TotalSeconds; Start-Sleep -Seconds ([int][math]::Max(1, [math]::Min($PollSec, $left))) }
  # v2 (27 Nov): a task still Running at the timeout is STOPPED, not just unregistered (unregistering leaves the instance running); the caller's end proof still checks by pid
  $stoppedNote = ''; $s2 = (Get-ScheduledTask -TaskPath $script:HvTaskPath -TaskName $Name -ErrorAction SilentlyContinue).State
  if ($s2 -eq 'Running') { try { Stop-ScheduledTask -TaskPath $script:HvTaskPath -TaskName $Name -ErrorAction Stop; $stoppedNote = ' [TIMEOUT: the task was still running and was STOPPED]' } catch { $stoppedNote = ' [TIMEOUT: could not stop the task: ' + $_.Exception.Message + ']' } }
  try { Unregister-ScheduledTask -TaskPath $script:HvTaskPath -TaskName $Name -Confirm:$false -ErrorAction Stop } catch { }
  return ('ran in the session of {0} (explorer session {1}) as task {2}{3} [state poll every {4} s]' -f $user, $exp.SessionId, $Name, $stoppedNote, $PollSec)
}

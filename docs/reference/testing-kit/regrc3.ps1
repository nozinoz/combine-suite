param([string]$Name, [string]$Script)
# like regrc2.ps1 but the task priority is NORMAL (4): Task Scheduler's default of 7 is "below normal" and the app inherits it
try { Unregister-ScheduledTask -TaskPath '\Harvesta\' -TaskName $Name -Confirm:$false -ErrorAction Stop } catch { }
$u=[System.Security.Principal.WindowsIdentity]::GetCurrent().Name
$pr=New-ScheduledTaskPrincipal -UserId $u -LogonType Interactive
$ac=New-ScheduledTaskAction -Execute 'conhost.exe' -Argument "--headless powershell.exe -NoProfile -ExecutionPolicy Bypass -File $Script"
$st=New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Hours 1) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
$st.Priority = 4
Register-ScheduledTask -TaskPath '\Harvesta\' -TaskName $Name -Principal $pr -Action $ac -Settings $st | Out-Null
Start-ScheduledTask -TaskPath '\Harvesta\' -TaskName $Name
'started ' + (Get-Date -Format HH:mm) + ' priority ' + $st.Priority

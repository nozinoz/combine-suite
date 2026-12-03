<#
.SYNOPSIS
  Keeps the laptop awake while Dev works on it remotely (the user's OK, 7 Nov 2026).

.DESCRIPTION
  "start" registers and starts a task in the signed-in user's session (Task Scheduler > Harvesta >
  KeepAwake). The task holds a system-required request (SetThreadExecutionState with CONTINUOUS
  and SYSTEM_REQUIRED, no display) until runs\keepawake.stop exists or -Hours have passed, then
  lets go. "stop" writes the stop file. "status" shows the request in powercfg /requests.
  Nothing in the power plans changes.

.EXAMPLE
  .\tools\keep-awake.ps1 start -Hours 12
  .\tools\keep-awake.ps1 stop
#>
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateSet('start', 'hold', 'stop', 'status')]
    [string]$Action,
    [double]$Hours = 12
)
$ErrorActionPreference = 'Stop'
$Repo = Split-Path $PSScriptRoot -Parent
$Stop = Join-Path $Repo 'runs\keepawake.stop'
switch ($Action) {
    'start' {
        Remove-Item $Stop -ErrorAction SilentlyContinue
        $me = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name
        $act = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument "--headless powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$PSCommandPath`" hold -Hours $Hours"
        $pr = New-ScheduledTaskPrincipal -UserId $me -LogonType Interactive
        $set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours ([math]::Ceiling($Hours) + 1)) -MultipleInstances IgnoreNew
        Register-ScheduledTask -TaskPath '\Harvesta\' -TaskName 'KeepAwake' -Action $act -Principal $pr -Settings $set -Force | Out-Null
        Start-ScheduledTask -TaskPath '\Harvesta\' -TaskName 'KeepAwake'
        "keep-awake started for up to $Hours h (stop: .\tools\keep-awake.ps1 stop)"
    }
    'hold' {
        Add-Type -Namespace Harvesta -Name Awake -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags);'
        $until = (Get-Date).AddHours($Hours)
        [void][Harvesta.Awake]::SetThreadExecutionState([uint32]'0x80000001')
        while ((Get-Date) -lt $until -and -not (Test-Path $Stop)) { Start-Sleep -Seconds 20 }
        [void][Harvesta.Awake]::SetThreadExecutionState([uint32]'0x80000000')
    }
    'stop' {
        Set-Content $Stop (Get-Date -Format o)
        'keep-awake asked to stop (within 20 s)'
    }
    'status' {
        powercfg /requests
    }
}

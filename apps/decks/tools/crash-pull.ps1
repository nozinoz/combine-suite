<#
.SYNOPSIS
  HV-080: fetch new crash reports from the research laptop (the Carbon) over the LAN.

.DESCRIPTION
  Runs on the mini PC every 10 minutes (Task Scheduler > Harvesta > CrashPull; "install" sets it
  up, "remove" takes it away). Lists %APPDATA%\Harvesta\crashes\crash *.txt on the laptop over SSH
  and copies each one not here yet into runs\crashes\. Every pull is one line in
  runs\crashes\pull.log; reports not yet analysed are listed in runs\crashes\new.txt, which Dev
  reads, analyses and reports to Harvesta-Reqs. Harvesta itself sends nothing: the gig laptop is
  offline (there the notice's "Copy report to..." puts a report on a USB stick).

.EXAMPLE
  .\tools\crash-pull.ps1 install
  .\tools\crash-pull.ps1 pull
#>
param([ValidateSet('pull', 'install', 'remove')][string]$Action = 'pull', [string]$HostName = 'carbon-nos')
$Repo = Split-Path $PSScriptRoot -Parent
$Dir = Join-Path $Repo 'runs\crashes'
$Log = Join-Path $Dir 'pull.log'
New-Item -ItemType Directory -Force $Dir | Out-Null
function Say($m) { Add-Content $Log "$(Get-Date -Format o)  $m" }
switch ($Action) {
    'install' {
        $act = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument "--headless powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$PSCommandPath`" pull"
        $trig = New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(1) -RepetitionInterval (New-TimeSpan -Minutes 10)
        $pr = New-ScheduledTaskPrincipal -UserId ([Security.Principal.WindowsIdentity]::GetCurrent().Name) -LogonType Interactive -RunLevel Limited
        $set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Minutes 5) -MultipleInstances IgnoreNew
        Register-ScheduledTask -TaskPath '\Harvesta\' -TaskName 'CrashPull' -Action $act -Trigger $trig -Principal $pr -Settings $set -Force | Out-Null
        Say 'installed (every 10 min)'
        'CrashPull installed: every 10 minutes'
    }
    'remove' {
        Unregister-ScheduledTask -TaskPath '\Harvesta\' -TaskName 'CrashPull' -Confirm:$false -ErrorAction SilentlyContinue
        Say 'removed'
    }
    'pull' {
        # The remote commands hold no double quotes: Windows' OpenSSH drops them on the way to the
        # laptop's PowerShell. No crashes folder yet is not an error (rc.28 and older have none).
        $list = 'Get-ChildItem (Join-Path $env:APPDATA Harvesta\crashes) -Filter crash*.txt -Name -ErrorAction SilentlyContinue | Sort-Object; exit 0'
        $names = @(ssh -o ConnectTimeout=10 -o BatchMode=yes $HostName $list 2>$null)
        if ($LASTEXITCODE -ne 0) { Say "laptop not reachable (ssh exit $LASTEXITCODE)"; exit }
        $got = @()
        for ($i = 0; $i -lt $names.Count; $i++) {
            $n = "$($names[$i])".Trim()
            if (-not $n) { continue }
            $local = Join-Path $Dir $n
            if (Test-Path -LiteralPath $local) { continue }
            # the remote file's text by its place in the same sorted list (names hold spaces)
            $read = "Get-ChildItem (Join-Path `$env:APPDATA Harvesta\crashes) -Filter crash*.txt | Sort-Object Name | Select-Object -Index $i | Get-Content -Raw"
            $text = ssh -o ConnectTimeout=10 -o BatchMode=yes $HostName $read 2>$null
            if ($LASTEXITCODE -ne 0 -or -not $text) { Say "could not read $n"; continue }
            Set-Content -LiteralPath $local -Value $text -Encoding utf8
            Add-Content (Join-Path $Dir 'new.txt') $n
            $got += $n
        }
        Say ("pulled {0} new of {1} on the laptop{2}" -f $got.Count, @($names).Count, $(if ($got) { ': ' + ($got -join '; ') } else { '' }))
    }
}

# observe.ps1 (25 Nov): ONE session wrapper: info line, proctrace (1 s light reader + start/stop trace + once-a-minute CPU snapshots) started FIRST, then the read-only Lenovo read-back inside the same session, then wait for the tracer. Changes nothing.
param([string]$Dir = 'C:\HvTest\trace', [int]$Seconds = 1800)
$boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
$exp = Get-Process explorer -ErrorAction SilentlyContinue | Sort-Object StartTime | Select-Object -First 1
$now = Get-Date
$info = Join-Path $Dir 'observe-info.txt'
$tp = Start-Process powershell -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Dir 'proctrace.ps1'), '-Out', $Dir, '-Seconds', $Seconds, '-SnapEvery', 60) -PassThru -WindowStyle Hidden
$st = Get-Date
('boot {0}; sign-in (first explorer) {1}; tracer started {2}; seconds since boot {3}; since sign-in {4}; admin {5}' -f $boot.ToString('HH:mm:ss'), $(if ($exp) { $exp.StartTime.ToString('HH:mm:ss') } else { 'none' }), $st.ToString('HH:mm:ss'), [int]($st - $boot).TotalSeconds, $(if ($exp) { [int]($st - $exp.StartTime).TotalSeconds } else { '?' }), ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) | Set-Content $info
# power state as found (read-only): mains or battery, sleep/display/hibernate timeouts for AC and DC, active plan
$bat = Get-CimInstance Win32_Battery
$pw = ('power as found: {0}; plan {1}' -f $(if ($bat) { 'battery status ' + (($bat | ForEach-Object BatteryStatus) -join ',') + ' (2 = on mains, 1 = discharging), charge ' + (($bat | ForEach-Object EstimatedChargeRemaining) -join ',') + '%' } else { 'no battery object' }), ((powercfg /getactivescheme) -replace '\s+', ' '))
$pw | Add-Content $info
foreach ($pair in @(@('SUB_SLEEP', 'STANDBYIDLE'), @('SUB_SLEEP', 'HIBERNATEIDLE'), @('SUB_VIDEO', 'VIDEOIDLE'))) { $q = (powercfg /q SCHEME_CURRENT $pair[0] $pair[1]) -join ' '; $ac = if ($q -match 'Current AC Power Setting Index:\s*(0x[0-9a-fA-F]+)') { [convert]::ToInt32($Matches[1], 16) } else { '?' }; $dc = if ($q -match 'Current DC Power Setting Index:\s*(0x[0-9a-fA-F]+)') { [convert]::ToInt32($Matches[1], 16) } else { '?' }; ('{0}/{1}: AC {2} s, DC {3} s (0 = never)' -f $pair[0], $pair[1], $ac, $dc) | Add-Content $info }
('harvesta_pro running: ' + @(Get-Process harvesta_pro -ErrorAction SilentlyContinue).Count) | Add-Content $info
Start-Sleep 20
& (Join-Path $Dir 'readback-lenovo.ps1') -Out (Join-Path $Dir 'readback.txt')
'readback finished ' + (Get-Date -Format HH:mm:ss) | Add-Content $info
$tp.WaitForExit(($Seconds + 120) * 1000) | Out-Null
'observe end ' + (Get-Date -Format HH:mm:ss) + '; helpers left: ' + @(Get-Process -Id $tp.Id -ErrorAction SilentlyContinue).Count | Add-Content $info

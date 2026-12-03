# carbon-facts-light.ps1 (25 Nov): READ-ONLY, light, facts only. No Appx, no all-task queries, no inventory. Changes nothing. ASCII only.
# Writes its output to C:\HvTest\prep\carbon-facts-light.txt as well as stdout; lists what C:\HvTest\prep holds.
param([string]$Dir = 'C:\HvTest\prep')
$ErrorActionPreference = 'SilentlyContinue'
New-Item -ItemType Directory -Force $Dir | Out-Null
$o = New-Object System.Collections.Generic.List[string]
function F($m) { $o.Add($m); $m }
$now = Get-Date
$os = Get-CimInstance Win32_OperatingSystem
F "now=$($now.ToString('yyyy-MM-dd HH:mm:ss')) host=$env:COMPUTERNAME account=$([Security.Principal.WindowsIdentity]::GetCurrent().Name)"
F ("boot=$($os.LastBootUpTime.ToString('yyyy-MM-dd HH:mm:ss')) ({0} s ago)" -f [int]($now - $os.LastBootUpTime).TotalSeconds)
F ("elevated=" + ([bool]((& "$env:SystemRoot\System32\whoami.exe" /groups) -match 'S-1-16-12288')))
F ("quser: " + ((& "$env:SystemRoot\System32\quser.exe" 2>&1) -join ' | '))
Get-Process -IncludeUserName -Name explorer | ForEach-Object { F ("explorer pid $($_.Id) user $($_.UserName) started $($_.StartTime.ToString('HH:mm:ss')) ({0} s ago)" -f [int]($now - $_.StartTime).TotalSeconds) }
$dj = Get-Process | Where-Object { $_.ProcessName -match 'harvesta_pro|Traktor|rekordbox|Serato|Mixxx' }
F ("DJ apps: " + $(if ($dj) { ($dj | ForEach-Object { "$($_.ProcessName)#$($_.Id)" }) -join ', ' } else { 'none running' }))
F ("power plan: " + ((powercfg /getactivescheme) -join ' '))
foreach ($s in @(@('SUB_SLEEP', 'STANDBYIDLE'), @('SUB_SLEEP', 'HIBERNATEIDLE'), @('SUB_VIDEO', 'VIDEOIDLE'), @('SUB_SLEEP', 'HYBRIDSLEEP'))) {
  $t = (powercfg /query SCHEME_CURRENT $s[0] $s[1]) -join ' '
  $ac = if ($t -match 'Current AC Power Setting Index:\s*(0x[0-9a-f]+)') { [Convert]::ToInt32($Matches[1], 16) } else { '?' }; $dc = if ($t -match 'Current DC Power Setting Index:\s*(0x[0-9a-f]+)') { [Convert]::ToInt32($Matches[1], 16) } else { '?' }
  F "power $($s[1]) (seconds, 0=never): AC=$ac battery=$dc" }
$b = Get-CimInstance Win32_Battery; if ($b) { F "battery: $($b.EstimatedChargeRemaining)% status=$($b.BatteryStatus) (2 = on AC, 1 = discharging)" } else { F 'battery: none reported' }
F ("powercfg requests: " + ((powercfg /requests) -join ' | ' -replace '\s+', ' '))
Get-ScheduledTask | Where-Object { $_.TaskName -match 'keep.?awake|caffeine|HvKeep' -or $_.TaskPath -match 'Harvesta' } | ForEach-Object { F "keep-awake-ish task: $($_.TaskPath)$($_.TaskName) state=$($_.State)" }
Get-Process | Where-Object { $_.ProcessName -match 'caffeine|keepawake|amphetamine|insomnia|PowerToys' } | ForEach-Object { F "keep-awake-ish process: $($_.ProcessName)#$($_.Id)" }
(netsh wlan show interfaces) | Where-Object { $_ -match 'Name|State|SSID|Signal|Radio|Receive rate|Channel' } | ForEach-Object { F ("wifi: " + $_.Trim()) }
Get-NetAdapter | Where-Object { $_.Status -ne 'Not Present' } | ForEach-Object { $a = $_; $pm = (Get-NetAdapterPowerManagement -Name $a.Name); F ("adapter $($a.Name) [$($a.InterfaceDescription)] status=$($a.Status) AllowComputerToTurnOffDevice=$($pm.AllowComputerToTurnOffDevice) WakeOnMagicPacket=$($pm.WakeOnMagicPacket)") }
Get-CimInstance Win32_PerfFormattedData_Counters_ThermalZoneInformation | ForEach-Object { F ("thermal zone '{0}' = {1} C" -f $_.Name, ([math]::Round($_.Temperature - 273.15, 1))) }
F ("CPU load now: " + (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime + "% (one sample)")
try { Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-Kernel-Power'; Id = 41, 42, 107, 109, 506, 507 } -MaxEvents 12 -ErrorAction Stop | ForEach-Object { F ("power event {0} id {1} {2}" -f $_.TimeCreated.ToString('MM-dd HH:mm:ss'), $_.Id, ($_.Message -split "`n")[0].Trim()) } } catch { F 'kernel-power events: none/denied' }
try { Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-Power-Troubleshooter' } -MaxEvents 4 -ErrorAction Stop | ForEach-Object { F ("wake event {0}: {1}" -f $_.TimeCreated.ToString('MM-dd HH:mm:ss'), (($_.Message -split "`n")[0..1] -join ' ').Trim()) } } catch { F 'power-troubleshooter events: none' }
try { Get-WinEvent -FilterHashtable @{ LogName = 'System'; Id = 1074, 6005, 6006, 6008, 12, 13 } -MaxEvents 8 -ErrorAction Stop | ForEach-Object { F ("boot/shutdown {0} id {1}" -f $_.TimeCreated.ToString('MM-dd HH:mm:ss'), $_.Id) } } catch {}
F ("C:\HvTest\prep holds: " + ((Get-ChildItem $Dir -Force | ForEach-Object { "$($_.Name) ($($_.Length) B, $($_.LastWriteTime.ToString('HH:mm:ss')))" }) -join '; '))
F ("C:\HvTest holds: " + ((Get-ChildItem 'C:\HvTest' -Force | ForEach-Object { $_.Name }) -join ', '))
$o | Set-Content (Join-Path $Dir 'carbon-facts-light.txt') -Encoding UTF8

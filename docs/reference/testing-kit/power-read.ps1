# power-read.ps1: READ-ONLY power facts (nothing is changed). powercfg /l, the active scheme, LIDACTION and USB selective suspend for every scheme (AC and DC), and MSPower_DeviceEnable ("allow the computer to turn off this device") for USB devices if the WMI class can be read.
$ErrorActionPreference = 'Continue'
'now ' + (Get-Date -Format 'HH:mm:ss')
'=== powercfg /l'
powercfg /l
'=== active scheme'
powercfg /getactivescheme
$guids = @(powercfg /l | ForEach-Object { if ($_ -match 'GUID:\s*([0-9a-fA-F-]{36})\s*\((.*?)\)') { [pscustomobject]@{ G = $Matches[1]; N = $Matches[2] } } })
foreach ($s in $guids) {
  '=== scheme {0} ({1}): LIDACTION (alias form)' -f $s.G, $s.N
  powercfg /q $s.G SUB_BUTTONS LIDACTION
  '=== scheme {0} ({1}): LIDACTION (GUIDs 4f971e89-eebd-4455-a8de-9e59040e7347 5ca83367-6e45-459f-a27b-476b1d01c936)' -f $s.G, $s.N
  powercfg /q $s.G 4f971e89-eebd-4455-a8de-9e59040e7347 5ca83367-6e45-459f-a27b-476b1d01c936
  '=== scheme {0} ({1}): USB settings subgroup 2a737441-1930-4402-8d77-b2bebba308a3' -f $s.G, $s.N
  powercfg /q $s.G 2a737441-1930-4402-8d77-b2bebba308a3
}
'=== MSPower_DeviceEnable (root\wmi), USB instances'
try { Get-CimInstance -Namespace root\wmi -ClassName MSPower_DeviceEnable -ErrorAction Stop | Where-Object { $_.InstanceName -match 'USB' } | ForEach-Object { '{0} Enable={1}' -f $_.InstanceName, $_.Enable } } catch { 'not read: ' + $_.Exception.Message }
'=== DB2 / Xone USB devices (PnP, read-only)'
try { Get-PnpDevice -PresentOnly -ErrorAction Stop | Where-Object { $_.InstanceId -match 'VID_0A4A' -or $_.FriendlyName -match 'Xone|DB2' } | ForEach-Object { '{0} | {1} | {2}' -f $_.InstanceId, $_.FriendlyName, $_.Status } } catch { 'not read: ' + $_.Exception.Message }

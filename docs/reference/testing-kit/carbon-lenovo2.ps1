# carbon-lenovo2.ps1 (25 Nov): the user's "remove the Lenovo items that can be safely removed", Carbon only. -Mode Snapshot is read-only. -Mode Apply changes only the named items and stops per item on any surprise. ASCII only.
# Removes: Store app E046963F.LenovoSettingsforEnterprise (all users + provisioned). DISABLES (never removes): services ImControllerService, UDCService, LenovoSmartStandby, SSMonitorSvc, LvfInstallService, LenovoAICC*; tasks under \Lenovo\ImController\ , \Lenovo\UDC\ , \Lenovo\SmartStandby\Daily analysis, \Lenovo\AICC\ (not the Uninstall ones).
# KEEP, never touched: LITSSVC, IBMPMSVC, \Lenovo\Power Manager\*, TPHKLOAD, LPlatSvc, Dolby, Synaptics, Wacom, every driver package, every task named Uninstall / Uninstall Monitor / UninstallTask.
param([ValidateSet('Snapshot', 'Apply')][string]$Mode = 'Snapshot', [string]$Dir = 'C:\HvTest\prep')
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Dir | Out-Null
$csv = Join-Path $Dir 'carbon-lenovo2-before.csv'; $log = Join-Path $Dir 'carbon-lenovo2-log.txt'
function Say($m) { $l = ('{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m); $l; Add-Content $log $l }
$svcNames = 'ImControllerService', 'UDCService', 'LenovoSmartStandby', 'SSMonitorSvc', 'LvfInstallService'
$keepSvc = 'LITSSVC', 'IBMPMSVC', 'TPHKLOAD', 'LPlatSvc', 'DolbyDAXAPI', 'DolbyFusionAPI'
$svcAll = @($svcNames) + @((Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Services\*' | Where-Object { $_.PSChildName -match '^LenovoAICC' } | ForEach-Object { $_.PSChildName })) | Select-Object -Unique
function IsTarget($t) {
  $p = $t.TaskPath + $t.TaskName
  if ($t.TaskName -match 'Uninstall') { return $false }
  if ($p -match '^\\Lenovo\\ImController\\' -or $p -match '^\\Lenovo\\UDC\\' -or $p -match '^\\Lenovo\\AICC\\') { return $true }
  if ($p -eq '\Lenovo\SmartStandby\Daily analysis') { return $true }
  return $false
}
$tasks = @(Get-ScheduledTask | Where-Object { $_.TaskPath -like '\Lenovo\*' } | Where-Object { IsTarget $_ })
function ServiceRow($n) { $k = "HKLM:\SYSTEM\CurrentControlSet\Services\$n"; if (-not (Test-Path $k)) { return $null }; $p = Get-ItemProperty $k; $s = Get-Service -Name $n; [pscustomobject]@{ kind = 'service'; name = $n; start = $p.Start; delayed = $(if ($p.DelayedAutostart -eq 1) { 1 } else { 0 }); state = [string]$s.Status; enabled = ''; image = $p.ImagePath } }
if ($Mode -eq 'Snapshot') {
  $rows = New-Object System.Collections.Generic.List[object]
  foreach ($n in $svcAll) { $r = ServiceRow $n; if ($r) { $rows.Add($r) } else { Say "snapshot: service $n not present" } }
  foreach ($t in $tasks) { $rows.Add([pscustomobject]@{ kind = 'task'; name = ($t.TaskPath + $t.TaskName); start = ''; delayed = ''; state = [string]$t.State; enabled = [string]$t.Settings.Enabled; image = (($t.Actions | ForEach-Object { $_.Execute }) -join ' | ') }) }
  foreach ($a in (Get-AppxPackage -AllUsers -Name 'E046963F.LenovoSettingsforEnterprise')) { $rows.Add([pscustomobject]@{ kind = 'appx'; name = $a.Name; start = ''; delayed = ''; state = 'installed'; enabled = ''; image = $a.PackageFullName }) }
  foreach ($a in (Get-AppxProvisionedPackage -Online | Where-Object { $_.DisplayName -eq 'E046963F.LenovoSettingsforEnterprise' })) { $rows.Add([pscustomobject]@{ kind = 'appx-provisioned'; name = $a.DisplayName; start = ''; delayed = ''; state = 'provisioned'; enabled = ''; image = $a.PackageName }) }
  foreach ($n in $keepSvc) { $r = ServiceRow $n; if ($r) { $r.kind = 'KEEP-service'; $rows.Add($r) } }
  $rows | Export-Csv $csv -NoTypeInformation -Encoding UTF8
  Say "snapshot written: $($rows.Count) rows -> $csv"; $rows | ForEach-Object { '{0} | {1} | start={2} delayed={3} state={4} enabled={5}' -f $_.kind, $_.name, $_.start, $_.delayed, $_.state, $_.enabled }
  exit 0
}
# ---------------- Apply
if (-not (Test-Path $csv)) { Say 'STOP: no snapshot file; run Snapshot first'; exit 2 }
if (@(Get-Process | Where-Object { $_.ProcessName -match 'harvesta_pro|Traktor|rekordbox|Serato|Mixxx' }).Count) { Say 'STOP: a DJ program is running (his)'; exit 3 }
$snap = Import-Csv $csv
function KeepState() { ($keepSvc | ForEach-Object { $x = Get-CimInstance Win32_Service -Filter "Name='$_'"; if ($x) { '{0}={1}/{2}' -f $_, $x.StartMode, $x.State } else { "$_=MISSING" } }) -join '; ' }
$k0 = KeepState; Say "KEEP before: $k0"
# 1. Appx
foreach ($a in (Get-AppxPackage -AllUsers -Name 'E046963F.LenovoSettingsforEnterprise')) { try { Remove-AppxPackage -Package $a.PackageFullName -AllUsers -ErrorAction Stop; Say "removed appx $($a.PackageFullName)" } catch { Say "appx NOT removed: $($_.Exception.Message)" } }
foreach ($a in (Get-AppxProvisionedPackage -Online | Where-Object { $_.DisplayName -eq 'E046963F.LenovoSettingsforEnterprise' })) { try { Remove-AppxProvisionedPackage -Online -PackageName $a.PackageName -ErrorAction Stop | Out-Null; Say "removed provisioned $($a.PackageName)" } catch { Say "provisioned NOT removed: $($_.Exception.Message)" } }
# 2. services: disable, then stop only if it stops cleanly (no force)
foreach ($s in ($snap | Where-Object { $_.kind -eq 'service' })) {
  $n = $s.name
  if ($keepSvc -contains $n) { Say "SKIP keep-listed $n"; continue }
  try { Set-Service -Name $n -StartupType Disabled -ErrorAction Stop; Say "service $n start type -> Disabled (was start=$($s.start) delayed=$($s.delayed) state=$($s.state))" } catch { Say "service $n NOT disabled: $($_.Exception.Message)"; continue }
  $sv = Get-Service -Name $n
  if ($sv.Status -eq 'Running') { try { Stop-Service -Name $n -ErrorAction Stop; Say "  $n stopped cleanly" } catch { Say "  $n did not stop cleanly (left running, no force): $($_.Exception.Message)" } }
}
# 3. tasks: disable
foreach ($t in ($snap | Where-Object { $_.kind -eq 'task' })) {
  $path = Split-Path $t.name -Parent; $nm = Split-Path $t.name -Leaf; $path = $path + '\'
  if ($nm -match 'Uninstall') { Say "SKIP uninstall-named task $($t.name)"; continue }
  try { Disable-ScheduledTask -TaskPath $path -TaskName $nm -ErrorAction Stop | Out-Null; Say "task $($t.name) disabled (was enabled=$($t.enabled) state=$($t.state))" } catch { Say "task $($t.name) NOT disabled: $($_.Exception.Message)" }
}
$k1 = KeepState; Say "KEEP after:  $k1"; Say $(if ($k0 -eq $k1) { 'KEEP list unchanged: OK' } else { 'WARNING: KEEP list state differs' })

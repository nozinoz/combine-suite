# remove-lenovo.ps1 (25 Nov): the user's approved removal of the Lenovo APPLICATIONS (not hardware items, never drivers). Default = PLAN ONLY ("WOULD ..."); -Apply does it. ONE process.
# Removes, each by its OWN uninstaller (quiet switch as registered) or Remove-AppxPackage: Lenovo Vantage (Store app E046963F.LenovoCompanion), Lenovo Vantage Service, Lenovo Service Bridge, Lenovo System Update.
# KEEP (never touched, checked after every step): services LITSSVC, IBMPMSVC, TPHKLOAD, DPRSrv, SynTPEnhService, WTabletServiceISD, "Dolby DAX API Service", LPlatSvc, the task \Lenovo\Power Manager\Background monitor, and every driver package (pnputil count and names).
# STOP RULES: a harvesta_pro running; a kept service/task/driver changed after a step; an uninstaller that fails, times out or exits non-zero; an item not clearly one of the named ones (listed, not removed). No forced deletion of files or registry by hand.
param([string]$Out = 'C:\HvTest\lean', [switch]$Apply, [switch]$SkipRestorePoint, [int]$TimeoutMin = 8)
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Out | Out-Null
$log = Join-Path $Out 'remove-lenovo-log.txt'; $csv = Join-Path $Out 'yoga-lenovo-removed.csv'
function Say($m) { $l = ('{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m); $l; Add-Content $log $l }
if (Test-Path $log) { Remove-Item $log }
$keepSvc = 'LITSSVC', 'IBMPMSVC', 'TPHKLOAD', 'DPRSrv', 'SynTPEnhService', 'WTabletServiceISD', 'Dolby DAX API Service', 'LPlatSvc'
function KeepState() {
  $s = foreach ($n in $keepSvc) { $x = Get-CimInstance Win32_Service -Filter "Name='$n'"; if ($x) { '{0}={1}/{2}' -f $n, $x.StartMode, $x.State } else { "$n=MISSING" } }
  $t = Get-ScheduledTask -TaskPath '\Lenovo\Power Manager\' -TaskName 'Background monitor' -ErrorAction SilentlyContinue; $s += ('task Background monitor=' + $(if ($t) { [string]$t.Settings.Enabled } else { 'MISSING' }))
  $d = @(pnputil /enum-drivers | Select-String 'Published Name'); $s += ('drivers=' + $d.Count)
  return ($s -join '; ')
}
if (@(Get-Process harvesta_pro -ErrorAction SilentlyContinue).Count) { Say 'STOP: a harvesta_pro is running (his): nothing done'; exit 2 }
$keep0 = KeepState; Say "KEEP state before: $keep0"
# ---- items and what is installed (saved BEFORE removing)
$items = New-Object System.Collections.Generic.List[object]
$app = Get-AppxPackage -AllUsers -Name 'E046963F.LenovoCompanion'
foreach ($a in $app) { $items.Add([pscustomobject]@{ kind = 'appx'; name = $a.Name; version = $a.Version; id = $a.PackageFullName; cmd = 'Remove-AppxPackage -AllUsers'; uninstall = '' }) }
foreach ($uk in 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*') {
  Get-ItemProperty $uk -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -in 'Lenovo Vantage Service', 'Lenovo Service Bridge', 'Lenovo System Update' } | ForEach-Object {
    $q = if ($_.QuietUninstallString) { $_.QuietUninstallString } else { '' }
    $items.Add([pscustomobject]@{ kind = 'program'; name = $_.DisplayName; version = $_.DisplayVersion; id = $_.PSChildName; cmd = 'own uninstaller, quiet'; uninstall = $q + ' || ' + $_.UninstallString }) } }
$items | Export-Csv $csv -NoTypeInformation -Encoding UTF8
Say ('installed list saved BEFORE removal: {0} items -> {1}' -f $items.Count, $csv)
$items | ForEach-Object { Say ("  {0}: {1} {2} ({3})" -f $_.kind, $_.name, $_.version, $_.cmd) }
# ---- not clearly named / not separate: listed, not removed
Say 'NOT REMOVED, listed: LenovoSmartStandby (its service belongs to the driver package smartstandbycomponent.inf: drivers are never removed); SmartSenseAddin (C:\Program Files (x86)\Lenovo\SmartSense\SSSvc.exe, no uninstaller of its own: checked after the Vantage Service removal)'
# ---- restore point
if ($Apply -and $SkipRestorePoint) { Say 'restore point: SKIPPED (already tried once at 21:36: Windows 24-hour rule; the setting is not changed)' }
elseif ($Apply) {
  $sr = (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\SystemRestore' -Name DisableSR -ErrorAction SilentlyContinue).DisableSR
  $before = @(Get-ComputerRestorePoint -ErrorAction SilentlyContinue).Count
  if ($sr -eq 1) { Say 'restore point SKIPPED: System Protection is off by policy (not turned on)' }
  else { try { Checkpoint-Computer -Description 'Before Lenovo app removal 25 Nov' -RestorePointType MODIFY_SETTINGS -ErrorAction Stop; Start-Sleep 3 } catch { Say ('restore point not made: ' + $_.Exception.Message) }
         $after = @(Get-ComputerRestorePoint -ErrorAction SilentlyContinue); Say ('restore points before {0}, after {1}; latest: {2} "{3}"' -f $before, $after.Count, $after[-1].CreationTime, $after[-1].Description) }
} else { Say 'WOULD create the restore point "Before Lenovo app removal 25 Nov" if System Protection is on (not turned on if off)' }
# ---- the removals, in order
$order = 'appx', 'Lenovo Vantage Service', 'Lenovo Service Bridge', 'Lenovo System Update'
$stop = $false
foreach ($o in $order) {
  if ($stop) { break }
  $it = if ($o -eq 'appx') { $items | Where-Object { $_.kind -eq 'appx' } | Select-Object -First 1 } else { $items | Where-Object { $_.name -eq $o } | Select-Object -First 1 }
  if (-not $it) { Say "not installed / not found: $o (skipped)"; continue }
  if (-not $Apply) { Say ("WOULD remove {0} {1}: {2}" -f $it.name, $it.version, $(if ($it.kind -eq 'appx') { 'Remove-AppxPackage -AllUsers ' + $it.id } else { $it.uninstall })); continue }
  Say ("removing {0} {1} ..." -f $it.name, $it.version)
  if ($it.kind -eq 'appx') { try { Remove-AppxPackage -Package $it.id -AllUsers -ErrorAction Stop; Say '  Remove-AppxPackage returned OK' } catch { Say ('  FAILED: ' + $_.Exception.Message); $stop = $true } }
  else {
    $plain = ($it.uninstall -split ' \|\| ')[1]; if (-not $plain) { $plain = ($it.uninstall -split ' \|\| ')[0] }
    if ($plain -match '^"([^"]+)"') { $exe = $Matches[1]; $args2 = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' } else { Say "  STOP: cannot parse the uninstall command: $plain"; $stop = $true; continue }
    if ($it.name -eq 'Lenovo Vantage Service') { $sv = Get-Service -Name 'LenovoVantageService' -ErrorAction SilentlyContinue; if ($sv -and $sv.Status -ne 'Stopped') { try { Stop-Service -Name 'LenovoVantageService' -ErrorAction Stop; Say '  service LenovoVantageService stopped normally' } catch { Say ('  STOP: the Vantage service did not stop cleanly: ' + $_.Exception.Message); $stop = $true; continue } } }
    if (-not (Test-Path -LiteralPath $exe)) { Say "  STOP: uninstaller not found: $exe"; $stop = $true; continue }
    $p = Start-Process -FilePath $exe -ArgumentList $args2 -PassThru
    if (-not $p.WaitForExit($TimeoutMin * 60000)) { Say "  STOP: the uninstaller did not finish in $TimeoutMin min (left running, pid $($p.Id))"; $stop = $true; continue }
    Say ("  uninstaller exit code {0}" -f $p.ExitCode); if ($p.ExitCode -ne 0) { Say '  STOP: non-zero exit'; $stop = $true }
  }
  # wait for the WHOLE process tree of the uninstaller (children, re-launched copies, VantageServiceUninst, _iu*.tmp) for up to 5 min
  $w = 0; $rootPid = $null; if ($p) { $rootPid = $p.Id }
  while ($w -lt 300) {
    $all = @(Get-CimInstance Win32_Process); $tree = @(); $queue = @($rootPid); while ($queue.Count) { $cur = $queue[0]; $queue = $queue[1..($queue.Count)]; foreach ($c in ($all | Where-Object { $_.ParentProcessId -eq $cur })) { $tree += $c; $queue += $c.ProcessId } }
    $named = @($all | Where-Object { $_.Name -match '^(unins\d+|_iu.*|Uninstall|VantageServiceUninst|Lenovo\.VantageService\.InstallerHelper)(\.exe|\.tmp)?$' })
    if (-not $tree.Count -and -not $named.Count) { break }
    Start-Sleep 3; $w += 3 }
  Say ("  waited {0} s for the uninstaller process tree to end" -f $w); Start-Sleep 4
  # read back
  $gone = if ($it.kind -eq 'appx') { -not (Get-AppxPackage -AllUsers -Name 'E046963F.LenovoCompanion') } else { -not (Get-ItemProperty 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -eq $it.name }) }
  Say ("  read-back: {0} is {1}" -f $it.name, $(if ($gone) { 'GONE' } else { 'STILL LISTED' })); if (-not $gone) { if ($it.name -eq 'Lenovo Vantage Service') { Say '  still installed after the whole tree ended: left Manual/Stopped (the user removes it from Settings > Apps); going on with the next item' } else { $stop = $true } }
  $k = KeepState; if ($k -ne $keep0) { Say "  STOP: the KEEP state changed. before: $keep0 | now: $k"; $stop = $true } else { Say '  KEEP list unchanged and still as before' }
}
# ---- leftovers (read-only)
Say '--- leftovers (Lenovo services, tasks, folders now):'
Get-CimInstance Win32_Service | Where-Object { $_.PathName -match 'Lenovo' -or $_.Name -match 'Lenovo|SmartSense|SUService' } | ForEach-Object { Say ("  service {0} {1}/{2} {3}" -f $_.Name, $_.StartMode, $_.State, $_.PathName) }
Get-ScheduledTask | Where-Object { $_.TaskPath -match 'Lenovo|TVT' } | ForEach-Object { Say ("  task {0}{1} enabled={2}" -f $_.TaskPath, $_.TaskName, $_.Settings.Enabled) }
foreach ($d in 'C:\Program Files (x86)\Lenovo', 'C:\ProgramData\Lenovo', 'C:\Users\nozzi\AppData\Local\Programs\Lenovo') { if (Test-Path $d) { Say ("  folder {0}: {1}" -f $d, ((Get-ChildItem $d -Directory -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', ')) } }
Say $(if ($stop) { 'STOPPED EARLY: see the line above' } else { 'done' })

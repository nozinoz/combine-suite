# carbon-prep.ps1 (25 Nov): READ-ONLY first job on the X1 Carbon. Changes, stops, disables, removes NOTHING.
# ONE process. Writes only into its own folder (default C:\HvTest\prep). Prints: FACTS, then the inventory CSV and the Lenovo plan CSV as base64 blocks
# between markers, so one ssh session carries everything back to the mini PC (decode there).  ASCII only.
# Adapted from inventory.ps1 + lenovo-plan.ps1 (Yoga): fixed 'Group' typo, startup folders of every profile, user's-own DJ software group, Lenovo task rows, Wacom pattern.
param([string]$Dir = 'C:\HvTest\prep', [string]$Stamp = '20261125')
$ErrorActionPreference = 'SilentlyContinue'
$existed = Test-Path $Dir
New-Item -ItemType Directory -Force $Dir | Out-Null
$outInv = Join-Path $Dir "carbon-inventory-$Stamp.csv"; $outPlan = Join-Path $Dir "carbon-lenovo-plan-raw-$Stamp.csv"; $outFacts = Join-Path $Dir "carbon-facts-$Stamp.txt"
$facts = New-Object System.Collections.Generic.List[string]
function Fact($m) { $facts.Add($m) }
Fact ("test folder $Dir : " + $(if ($existed) { 'already existed' } else { 'CREATED by this run' }) + "; C:\HvTest existed-check done")
# ================= FACTS =================
$id = [Security.Principal.WindowsIdentity]::GetCurrent(); $pr = New-Object Security.Principal.WindowsPrincipal($id)
$admin = $pr.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$elev = $false; try { $elev = (& "$env:SystemRoot\System32\whoami.exe" /groups) -match 'S-1-16-12288' } catch {}
Fact "host=$env:COMPUTERNAME account=$($id.Name) admin-role=$admin high-integrity(elevated)=$([bool]$elev) PS=$($PSVersionTable.PSVersion)"
$os = Get-CimInstance Win32_OperatingSystem
Fact "OS=$($os.Caption) $($os.Version) build $($os.BuildNumber); now=$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss'); LastBootUpTime=$($os.LastBootUpTime.ToString('yyyy-MM-dd HH:mm:ss')); uptime_h=$([math]::Round(((Get-Date) - $os.LastBootUpTime).TotalHours,1))"
$fs = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power' -Name HiberbootEnabled; Fact "fast-startup (HiberbootEnabled)=$($fs.HiberbootEnabled)  (1 = LastBootUpTime may reflect a hybrid boot, not a cold boot)"
try { $rs = Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-Power-Troubleshooter'; Id = 1 } -MaxEvents 1 -ErrorAction Stop; Fact "last resume from sleep/hibernate: $($rs.TimeCreated.ToString('yyyy-MM-dd HH:mm:ss'))" } catch { Fact 'last resume event: none found' }
$q = (query user 2>&1) -join ' | '; Fact "signed in (query user): $q"
Get-Process -IncludeUserName -Name explorer | ForEach-Object { Fact "explorer pid $($_.Id) user $($_.UserName)" }
$dj = Get-Process | Where-Object { $_.ProcessName -match 'harvesta_pro|Traktor|rekordbox|Serato|Mixxx' }
Fact ("DJ apps running: " + $(if ($dj) { ($dj | ForEach-Object { "$($_.ProcessName)#$($_.Id)" }) -join ', ' } else { 'NONE of harvesta_pro / Traktor / rekordbox / Serato / Mixxx' }))
Fact ("power plan: " + ((powercfg /getactivescheme) -join ' '))
$pw = (powercfg /query SCHEME_CURRENT SUB_SLEEP STANDBYIDLE 2>&1) -join ' ' ; Fact "sleep timeout query: $($pw -replace '\s+',' ')"
$c = Get-PSDrive C; Fact ("free disk C: {0} GB of {1} GB" -f [math]::Round($c.Free / 1GB, 1), [math]::Round(($c.Free + $c.Used) / 1GB, 1))
$b = Get-CimInstance Win32_Battery; if ($b) { Fact "battery: charge=$($b.EstimatedChargeRemaining)% status=$($b.BatteryStatus) (2=on AC)" } else { Fact 'battery: none reported' }
Get-CimInstance Win32_PerfFormattedData_Counters_ThermalZoneInformation | ForEach-Object { Fact ("thermal zone '{0}' = {1} C (perf counter, Kelvin {2})" -f $_.Name, ([math]::Round($_.Temperature - 273.15, 1)), $_.Temperature) }
Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature | ForEach-Object { Fact ("ACPI thermal zone '{0}' = {1} C" -f $_.InstanceName, ([math]::Round($_.CurrentTemperature / 10 - 273.15, 1))) }
$cpu = (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'"); Fact "CPU load now (_Total, one instant): $($cpu.PercentProcessorTime)%  [single sample, not an average]"
$cs = Get-CimInstance Win32_ComputerSystem; Fact ("model: $($cs.Manufacturer) $($cs.Model); RAM {0} GB; processes {1}" -f [math]::Round($cs.TotalPhysicalMemory / 1GB, 1), @(Get-Process).Count)
# ================= INVENTORY =================
$rows = New-Object System.Collections.Generic.List[object]
$ver = @{}
function Company($path) {
  if (-not $path) { return '' }
  $p = ($path -replace '^"?([^"]*\.(exe|dll|sys))"?.*$', '$1'); $p = [Environment]::ExpandEnvironmentVariables($p)
  if ($ver.ContainsKey($p)) { return $ver[$p] }
  $c = ''; try { if (Test-Path -LiteralPath $p) { $c = (Get-Item -LiteralPath $p).VersionInfo.CompanyName } } catch {}
  $ver[$p] = [string]$c; return [string]$c
}
function GroupOf($company, $name, $path) {
  $s = "$company $name $path"
  if ($s -match 'HvTest|Harvesta|KeepAwake|OpenSSH|sshd|ssh-agent') { return 'ours' }
  if ($s -match 'Traktor|Native Instruments|rekordbox|Pioneer|AlphaTheta|Serato|Mixxx|Xone|Allen ?& ?Heath') { return 'user' }
  if ($s -match 'Lenovo|Vantage|LSB|ThinkPad|TVT|Smart ?Standby|Dolby|Synaptics|SynTP|Wacom') { return 'Lenovo' }
  if ($company -match 'Microsoft') { return 'Microsoft' }
  if ($path -match 'C:\\Users\\') { return 'user' }
  return 'other vendor'
}
$essRx = '^(WinDefend|Sense|WdNisSvc|WdNisDrv|WdFilter|MDCoreSvc|SecurityHealthService|wscsvc|mpssvc|BFE|wuauserv|UsoSvc|WaaSMedicSvc|TrustedInstaller|bits|CryptSvc|Audiosrv|AudioEndpointBuilder|AudioSrv|MMCSS|Xone|DB2|usb|USB|HidUsb|Dhcp|Dnscache|NlaSvc|netprofm|nsi|WlanSvc|Wcmsvc|LanmanWorkstation|LanmanServer|W32Time|sshd|ssh-agent|RpcSs|RpcEptMapper|DcomLaunch|LSM|PlugPlay|Power|ProfSvc|EventLog|Schedule|SystemEventsBroker|TimeBrokerSvc|StateRepository|gpsvc|UserManager|SamSs|lsass|CoreMessagingRegistrar|BrokerInfrastructure|Winmgmt|VaultSvc|KeyIso|nvagent|Themes|DPS|iphlpsvc|WinHttpAutoProxySvc|DoSvc|TermService|ShellHWDetection|CDPSvc|FontCache|DispBrokerDesktopSvc|DisplayEnhancementService|OneSyncSvc|StorSvc|DeviceInstall|DsmSvc|BthServ|NcbService)'
Get-CimInstance Win32_Service | ForEach-Object {
  $path = $_.PathName; $co = Company $path
  $key = "HKLM:\SYSTEM\CurrentControlSet\Services\$($_.Name)"
  $delayed = (Get-ItemProperty $key -Name DelayedAutostart).DelayedAutostart; $trig = Test-Path "$key\TriggerInfo"
  $start = $_.StartMode + $(if ($delayed -eq 1) { ' (delayed)' } else { '' }) + $(if ($trig) { ' +trigger' } else { '' })
  $grp = GroupOf $co "$($_.Name) $($_.DisplayName)" $path
  $ess = if ($_.Name -match $essRx -or $_.DisplayName -match 'Defender|Firewall|Windows Update|Audio|USB|Time|Network|DHCP|DNS|OpenSSH|Remote Procedure|Cryptographic|Plug and Play|Power|Security|Event Log|Task Scheduler') { 'keep' } elseif ($_.State -eq 'Running' -or $_.StartMode -eq 'Auto') { 'candidate' } else { '' }
  $rows.Add([pscustomobject]@{ kind = 'service'; name = $_.Name; display = $_.DisplayName; company = $co; state = $_.State; start = $start; account_or_author = $_.StartName; triggers = ''; last_run = ''; next_run = ''; action_or_path = $path; cpu_s = ''; mem_mb = ''; group = $grp; essential = $ess })
}
Get-ScheduledTask | ForEach-Object {
  $t = $_; $i = Get-ScheduledTaskInfo -TaskPath $t.TaskPath -TaskName $t.TaskName
  $trg = ($t.Triggers | ForEach-Object { ($_.CimClass.CimClassName -replace '^MSFT_Task', '' -replace 'Trigger$', '') }) -join '+'
  $act = ($t.Actions | ForEach-Object { ($_.Execute + ' ' + $_.Arguments).Trim() }) -join ' | '
  $exe = ($t.Actions | Select-Object -First 1).Execute; $co = Company $exe
  $grp = GroupOf $co "$($t.TaskPath)$($t.TaskName) $($t.Author)" $act
  if ($t.TaskPath -match '^\\Harvesta\\') { $grp = 'ours' }
  $ess = if ($t.TaskPath -match 'Windows Defender|WindowsUpdate|UpdateOrchestrator|Time Synchronization|Plug and Play|Servicing|DeviceDirectoryClient|WindowsBackup|Registry|CertificateServicesClient|Security|TPM|BitLocker|MemoryDiagnostic') { 'keep' } elseif ($t.State -ne 'Disabled') { 'candidate' } else { '' }
  $lr = if ($i.LastRunTime -and $i.LastRunTime.Year -gt 2000) { $i.LastRunTime.ToString('yyyy-MM-dd HH:mm:ss') } else { '' }; $nr = if ($i.NextRunTime -and $i.NextRunTime.Year -gt 2000) { $i.NextRunTime.ToString('yyyy-MM-dd HH:mm:ss') } else { '' }
  $rows.Add([pscustomobject]@{ kind = 'task'; name = ($t.TaskPath + $t.TaskName); display = ''; company = $co; state = [string]$t.State; start = ''; account_or_author = [string]$t.Author; triggers = $trg; last_run = $lr; next_run = $nr; action_or_path = $act; cpu_s = ''; mem_mb = ''; group = $grp; essential = $ess })
}
$runKeys = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Run', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\RunOnce', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce'
$appr = @{}
foreach ($ak in 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder') {
  $k = Get-Item $ak; if ($k) { foreach ($n in $k.GetValueNames()) { $b = $k.GetValue($n); if ($b -is [byte[]]) { $appr[$n] = $(if ($b[0] -band 1) { 'disabled' } else { 'enabled' }) } } } }
foreach ($rk in $runKeys) { $k = Get-Item $rk; if ($k) { foreach ($n in $k.GetValueNames()) { $v = [string]$k.GetValue($n); $co = Company $v; $rows.Add([pscustomobject]@{ kind = 'startup'; name = $n; display = $rk; company = $co; state = $(if ($appr.ContainsKey($n)) { $appr[$n] } else { 'enabled (no Task Manager override)' }); start = 'at logon'; account_or_author = ''; triggers = 'Run key'; last_run = ''; next_run = ''; action_or_path = $v; cpu_s = ''; mem_mb = ''; group = (GroupOf $co $n $v); essential = 'candidate' }) } } }
$sfs = @("$env:ProgramData\Microsoft\Windows\Start Menu\Programs\Startup"); Get-ChildItem 'C:\Users' -Directory -Force | ForEach-Object { $sfs += (Join-Path $_.FullName 'AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup') }
foreach ($sf in $sfs) {
  Get-ChildItem $sf -Force -File | Where-Object { $_.Name -ne 'desktop.ini' } | ForEach-Object { $rows.Add([pscustomobject]@{ kind = 'startup'; name = $_.Name; display = $sf; company = ''; state = $(if ($appr.ContainsKey($_.Name)) { $appr[$_.Name] } else { 'enabled' }); start = 'at logon'; account_or_author = ''; triggers = 'Startup folder'; last_run = ''; next_run = ''; action_or_path = $_.FullName; cpu_s = ''; mem_mb = ''; group = (GroupOf '' $_.Name $_.FullName); essential = 'candidate' }) } }
$svcNames = ($rows | Where-Object { $_.kind -eq 'service' }); $taskRows = ($rows | Where-Object { $_.kind -eq 'task' }); $suRows = ($rows | Where-Object { $_.kind -eq 'startup' })
function Links($appName, $pub) { $k = ($appName -split ' ')[0]; if ($k.Length -lt 4) { return '' }; $s = ($svcNames | Where-Object { $_.display -match [regex]::Escape($k) -or $_.action_or_path -match [regex]::Escape($k) }).Count; $t = ($taskRows | Where-Object { $_.name -match [regex]::Escape($k) -or $_.action_or_path -match [regex]::Escape($k) }).Count; $u = ($suRows | Where-Object { $_.name -match [regex]::Escape($k) -or $_.action_or_path -match [regex]::Escape($k) }).Count; return "services=$s; tasks=$t; startup=$u" }
foreach ($uk in 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*') {
  Get-ItemProperty $uk | Where-Object { $_.DisplayName -and -not $_.SystemComponent } | ForEach-Object { $pub = [string]$_.Publisher; $grp = GroupOf $pub $_.DisplayName ''
    $rows.Add([pscustomobject]@{ kind = 'app'; name = $_.DisplayName; display = $_.DisplayVersion; company = $pub; state = 'installed'; start = ''; account_or_author = ''; triggers = (Links $_.DisplayName $pub); last_run = ''; next_run = ''; action_or_path = $_.InstallLocation; cpu_s = ''; mem_mb = ''; group = $grp; essential = '' }) } }
Get-AppxPackage -AllUsers | Where-Object { $_.SignatureKind -ne 'System' -or $_.Name -match 'Lenovo|Dolby|Synaptics|Wacom' } | ForEach-Object { $grp = GroupOf $_.Publisher $_.Name ''
  $rows.Add([pscustomobject]@{ kind = 'app'; name = $_.Name; display = 'Store package ' + $_.Version; company = $_.Publisher; state = [string]$_.Status; start = ''; account_or_author = ''; triggers = (Links $_.Name ''); last_run = ''; next_run = ''; action_or_path = $_.InstallLocation; cpu_s = ''; mem_mb = ''; group = $grp; essential = '' }) }
Get-Process | ForEach-Object { $p = $_; $path = ''; try { $path = $p.Path } catch {}; $co = Company $path; $cpu = ''; try { $cpu = [math]::Round($p.TotalProcessorTime.TotalSeconds, 1) } catch {}
  $rows.Add([pscustomobject]@{ kind = 'process'; name = $p.ProcessName; display = "pid $($p.Id)"; company = $co; state = 'running'; start = $(try { $p.StartTime.ToString('HH:mm:ss') } catch { '' }); account_or_author = ''; triggers = ''; last_run = ''; next_run = ''; action_or_path = $path; cpu_s = $cpu; mem_mb = [math]::Round($p.WorkingSet64 / 1MB, 1); group = (GroupOf $co $p.ProcessName $path); essential = '' }) }
$rows | Export-Csv -Path $outInv -NoTypeInformation -Encoding UTF8
Fact "inventory rows: $($rows.Count) -> $outInv"
# ================= LENOVO PLAN (raw; classes A/B/C are assigned on the mini PC) =================
$prow = New-Object System.Collections.Generic.List[object]
function Add($section, $kind, $name, $ver, $pub, $how, $owner, $note) { $prow.Add([pscustomobject]@{ section = $section; kind = $kind; name = $name; version = $ver; publisher = $pub; how_removed = $how; owner_or_path = $owner; depends_or_note = $note }) }
$rx = 'Lenovo|Vantage|E046963F|ThinkPad|Smart ?Standby|SmartSense|Smart ?Performance|Service ?Bridge|TVT|TVSU|IBMPM|LITS|Intelligent Thermal|Power Manager|Hotkey|TPHK|Dolby|Synaptics|Wacom|ISD Tablet'
Get-AppxPackage -AllUsers | Where-Object { $_.Name -match $rx -or $_.Publisher -match 'Lenovo|E046963F|Dolby|Synaptics|Wacom' } | ForEach-Object { Add 'appx' 'AppX (all users)' $_.Name $_.Version $_.Publisher 'Remove-AppxPackage -AllUsers (per user) and Remove-AppxProvisionedPackage' $_.InstallLocation ("PackageFullName=" + $_.PackageFullName + "; SignatureKind=" + $_.SignatureKind) }
Get-AppxProvisionedPackage -Online | Where-Object { $_.DisplayName -match $rx } | ForEach-Object { Add 'appx' 'AppX provisioned (new users)' $_.DisplayName $_.Version '' 'Remove-AppxProvisionedPackage -Online' $_.PackageName '' }
foreach ($uk in 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*') {
  Get-ItemProperty $uk | Where-Object { $_.DisplayName -and ($_.DisplayName -match $rx -or $_.Publisher -match 'Lenovo|Dolby|Synaptics|Wacom') } | ForEach-Object {
    Add 'program' 'classic program' $_.DisplayName $_.DisplayVersion $_.Publisher ('uninstall string: ' + $_.UninstallString + $(if ($_.QuietUninstallString) { ' | quiet: ' + $_.QuietUninstallString } else { ' | quiet switch: none registered' })) $_.InstallLocation ('system_component=' + $_.SystemComponent + '; key=' + $_.PSChildName) } }
$progs = @($prow | Where-Object { $_.section -eq 'program' })
Get-CimInstance Win32_Service | Where-Object { $_.PathName -match $rx -or $_.DisplayName -match $rx -or $_.Name -match $rx } | ForEach-Object {
  $p = ($_.PathName -replace '^"?([^"]*?\.exe)"?.*$', '$1'); $own = ''; foreach ($g in $progs) { if ($g.owner_or_path -and $p -like ($g.owner_or_path.TrimEnd('\') + '*')) { $own = $g.name; break } }
  if (-not $own) { if ($p -match 'DriverStore') { $own = 'driver store package' } elseif ($p -match 'WindowsApps') { $own = 'AppX package (' + (($p -split '\\')[3]) + ')' } else { $own = '(owner not found by path)' } }
  Add 'service' 'service' $_.Name '' ((Get-Item $p).VersionInfo.CompanyName) ('start type ' + $_.StartMode + ', now ' + $_.State) $p ("display=$($_.DisplayName); owning package: $own") }
Get-ScheduledTask | Where-Object { $_.TaskPath -match 'Lenovo|Vantage' -or $_.TaskName -match 'Lenovo|Vantage' -or (($_.Actions | ForEach-Object { $_.Execute }) -join ' ') -match 'Lenovo|Vantage' } | ForEach-Object {
  $i = Get-ScheduledTaskInfo -TaskPath $_.TaskPath -TaskName $_.TaskName
  Add 'task' 'scheduled task' ($_.TaskPath + $_.TaskName) '' ([string]$_.Author) ('state ' + $_.State) (($_.Actions | ForEach-Object { ($_.Execute + ' ' + $_.Arguments).Trim() }) -join ' | ') ("last_run=$($i.LastRunTime); next_run=$($i.NextRunTime); triggers=" + (($_.Triggers | ForEach-Object { $_.CimClass.CimClassName -replace '^MSFT_Task', '' }) -join '+')) }
$blk = @{}
foreach ($l in (pnputil /enum-drivers)) { if ($l -match '^\s*$') { if ($blk.Count) { if (($blk.Values -join ' ') -match 'Lenovo|Synaptics|Wacom|Dolby|Intel\(R\) Dynamic|Realtek') { Add 'driver' 'driver package' $blk['Original Name'] $blk['Driver Version'] $blk['Provider Name'] 'pnputil /delete-driver (never proposed)' $blk['Published Name'] ('class ' + $blk['Class Name']) }; $blk = @{} } } elseif ($l -match '^\s*([^:]+):\s*(.*)$') { $blk[$Matches[1].Trim()] = $Matches[2].Trim() } }
$sr = (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\SystemRestore' -Name DisableSR).DisableSR
$rpi = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore' -Name RPSessionInterval).RPSessionInterval
$shadow = (vssadmin list shadowstorage 2>&1) -join ' | '
$rp = @(Get-ComputerRestorePoint -ErrorAction SilentlyContinue)
Add 'restore' 'System Protection' 'System Restore for C:' '' '' 'read-only check' '' ("policy DisableSR=$sr; RPSessionInterval=$rpi; restore points existing: $($rp.Count) $(if ($rp.Count) { '(latest ' + $rp[-1].CreationTime + ' ' + $rp[-1].Description + ')' }); shadow storage: $shadow")
$prow | Export-Csv -Path $outPlan -NoTypeInformation -Encoding UTF8
Fact "lenovo plan raw rows: $($prow.Count) -> $outPlan"
Fact "files written in $Dir : $outFacts, $outInv, $outPlan"
$facts | Set-Content -Path $outFacts -Encoding UTF8
# ================= OUTPUT =================
'===FACTS-BEGIN==='; $facts; '===FACTS-END==='
foreach ($f in @(@('INV', $outInv), @('PLAN', $outPlan))) { "===$($f[0])-B64-BEGIN==="; [Convert]::ToBase64String([IO.File]::ReadAllBytes($f[1])); "===$($f[0])-B64-END===" }
'===DONE==='

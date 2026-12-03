# inventory.ps1 (25 Nov): READ-ONLY inventory of everything that runs without the user starting it. Changes, stops and disables NOTHING. One process, one output CSV.
# Rows: kind (service / task / startup / app / process), name, display, company, state, start, account_or_author, triggers, last_run, next_run, action_or_path, cpu_s, mem_mb, group (Lenovo / Microsoft / other vendor / ours / user), essential (keep / candidate / blank)
param([string]$Out = 'C:\HvTest\inventory\yoga-inventory.csv')
$ErrorActionPreference = 'SilentlyContinue'
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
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
  if ($s -match 'Lenovo|Vantage|LSB|ThinkPad|TVT|Smart ?Standby|Dolby|Synaptics|SynTP') { return 'Lenovo' }
  if ($company -match 'Microsoft') { return 'Microsoft' }
  if ($path -match 'C:\\Users\\') { return 'user' }
  if ($company) { return 'other vendor' } else { return 'other vendor' }
}
# essential = the user's "do not propose" list: Defender, firewall, Windows Update security, drivers, audio, USB, networking, time, our toolset and the remote connection
$essRx = '^(WinDefend|Sense|WdNisSvc|WdNisDrv|WdFilter|MDCoreSvc|SecurityHealthService|wscsvc|mpssvc|BFE|wuauserv|UsoSvc|WaaSMedicSvc|TrustedInstaller|bits|CryptSvc|Audiosrv|AudioEndpointBuilder|AudioSrv|MMCSS|Xone|DB2|usb|USB|HidUsb|Dhcp|Dnscache|NlaSvc|netprofm|nsi|WlanSvc|Wcmsvc|LanmanWorkstation|LanmanServer|W32Time|sshd|ssh-agent|RpcSs|RpcEptMapper|DcomLaunch|LSM|PlugPlay|Power|ProfSvc|EventLog|Schedule|SystemEventsBroker|TimeBrokerSvc|StateRepository|gpsvc|UserManager|SamSs|lsass|CoreMessagingRegistrar|BrokerInfrastructure|Winmgmt|VaultSvc|KeyIso|nvagent|Themes|DPS|iphlpsvc|WinHttpAutoProxySvc|DoSvc|TermService|ShellHWDetection|CDPSvc|FontCache|DispBrokerDesktopSvc|DisplayEnhancementService|OneSyncSvc|StorSvc|DeviceInstall|DsmSvc|BthServ|NcbService)'
# ---- services
Get-CimInstance Win32_Service | ForEach-Object {
  $path = $_.PathName; $co = Company $path
  $key = "HKLM:\SYSTEM\CurrentControlSet\Services\$($_.Name)"
  $delayed = (Get-ItemProperty $key -Name DelayedAutostart).DelayedAutostart; $trig = Test-Path "$key\TriggerInfo"
  $start = $_.StartMode + $(if ($delayed -eq 1) { ' (delayed)' } else { '' }) + $(if ($trig) { ' +trigger' } else { '' })
  $grp = GroupOf $co "$($_.Name) $($_.DisplayName)" $path
  $ess = if ($_.Name -match $essRx -or $_.DisplayName -match 'Defender|Firewall|Windows Update|Audio|USB|Time|Network|DHCP|DNS|OpenSSH|Remote Procedure|Cryptographic|Plug and Play|Power|Security|Event Log|Task Scheduler') { 'keep' } elseif ($_.State -eq 'Running' -or $_.StartMode -eq 'Auto') { 'candidate' } else { '' }
  $rows.Add([pscustomobject]@{ kind = 'service'; name = $_.Name; display = $_.DisplayName; company = $co; state = $_.State; start = $start; account_or_author = $_.StartName; triggers = ''; last_run = ''; next_run = ''; action_or_path = $path; cpu_s = ''; mem_mb = ''; group = $grp; essential = $ess })
}
# ---- scheduled tasks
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
# ---- start-up entries: Run / RunOnce (HKLM, HKCU, WOW6432), Startup folders, StartupApproved (enabled/disabled)
$runKeys = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Run', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\RunOnce', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce'
$appr = @{}
foreach ($ak in 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder') {
  $k = Get-Item $ak; if ($k) { foreach ($n in $k.GetValueNames()) { $b = $k.GetValue($n); if ($b -is [byte[]]) { $appr[$n] = $(if ($b[0] -band 1) { 'disabled' } else { 'enabled' }) } } } }
foreach ($rk in $runKeys) { $k = Get-Item $rk; if ($k) { foreach ($n in $k.GetValueNames()) { $v = [string]$k.GetValue($n); $co = Company $v; $rows.Add([pscustomobject]@{ kind = 'startup'; name = $n; display = $rk; company = $co; state = $(if ($appr.ContainsKey($n)) { $appr[$n] } else { 'enabled (no Task Manager override)' }); start = 'at logon'; account_or_author = ''; triggers = 'Run key'; last_run = ''; next_run = ''; action_or_path = $v; cpu_s = ''; mem_mb = ''; group = (GroupOf $co $n $v); essential = 'candidate' }) } } }
foreach ($sf in "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\Startup", "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Startup", 'C:\Users\nozzi\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup') {
  Get-ChildItem $sf -Force -File | Where-Object { $_.Name -ne 'desktop.ini' } | ForEach-Object { $rows.Add([pscustomobject]@{ kind = 'startup'; name = $_.Name; display = $sf; company = ''; state = $(if ($appr.ContainsKey($_.Name)) { $appr[$_.Name] } else { 'enabled' }); start = 'at logon'; account_or_author = ''; triggers = 'Startup folder'; last_run = ''; next_run = ''; action_or_path = $_.FullName; cpu_s = ''; mem_mb = ''; group = (Group '' $_.Name $_.FullName); essential = 'candidate' }) } }
# ---- installed apps (Uninstall keys, Store packages), vendor software flagged with whether it has a service, task or start-up entry
$svcNames = ($rows | Where-Object { $_.kind -eq 'service' }) ; $taskRows = ($rows | Where-Object { $_.kind -eq 'task' }); $suRows = ($rows | Where-Object { $_.kind -eq 'startup' })
function Links($appName, $pub) { $k = ($appName -split ' ')[0]; if ($k.Length -lt 4) { return '' }; $s = ($svcNames | Where-Object { $_.display -match [regex]::Escape($k) -or $_.action_or_path -match [regex]::Escape($k) }).Count; $t = ($taskRows | Where-Object { $_.name -match [regex]::Escape($k) -or $_.action_or_path -match [regex]::Escape($k) }).Count; $u = ($suRows | Where-Object { $_.name -match [regex]::Escape($k) -or $_.action_or_path -match [regex]::Escape($k) }).Count; return "services=$s; tasks=$t; startup=$u" }
foreach ($uk in 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*') {
  Get-ItemProperty $uk | Where-Object { $_.DisplayName -and -not $_.SystemComponent } | ForEach-Object { $pub = [string]$_.Publisher; $grp = GroupOf $pub $_.DisplayName ''
    $rows.Add([pscustomobject]@{ kind = 'app'; name = $_.DisplayName; display = $_.DisplayVersion; company = $pub; state = 'installed'; start = ''; account_or_author = ''; triggers = (Links $_.DisplayName $pub); last_run = ''; next_run = ''; action_or_path = $_.InstallLocation; cpu_s = ''; mem_mb = ''; group = $grp; essential = '' }) } }
Get-AppxPackage -AllUsers | Where-Object { $_.SignatureKind -ne 'System' -or $_.Name -match 'Lenovo|Dolby|Synaptics' } | ForEach-Object { $grp = GroupOf $_.Publisher $_.Name ''
  $rows.Add([pscustomobject]@{ kind = 'app'; name = $_.Name; display = 'Store package ' + $_.Version; company = $_.Publisher; state = [string]$_.Status; start = ''; account_or_author = ''; triggers = (Links $_.Name ''); last_run = ''; next_run = ''; action_or_path = $_.InstallLocation; cpu_s = ''; mem_mb = ''; group = $grp; essential = '' }) }
# ---- processes now, with company, CPU time since boot, memory
Get-Process | ForEach-Object { $p = $_; $path = ''; try { $path = $p.Path } catch {}; $co = Company $path; $cpu = ''; try { $cpu = [math]::Round($p.TotalProcessorTime.TotalSeconds, 1) } catch {}
  $rows.Add([pscustomobject]@{ kind = 'process'; name = $p.ProcessName; display = "pid $($p.Id)"; company = $co; state = 'running'; start = $(try { $p.StartTime.ToString('HH:mm:ss') } catch { '' }); account_or_author = ''; triggers = ''; last_run = ''; next_run = ''; action_or_path = $path; cpu_s = $cpu; mem_mb = [math]::Round($p.WorkingSet64 / 1MB, 1); group = (GroupOf $co $p.ProcessName $path); essential = '' }) }
$rows | Export-Csv -Path $Out -NoTypeInformation -Encoding UTF8
"rows: $($rows.Count) -> $Out"
$rows | Group-Object kind, group | Sort-Object Name | ForEach-Object { '{0}: {1}' -f $_.Name, $_.Count }

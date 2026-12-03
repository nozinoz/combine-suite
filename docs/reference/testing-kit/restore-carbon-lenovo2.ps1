# restore-carbon-lenovo2.ps1 (25 Nov): puts the services and tasks changed by carbon-lenovo2.ps1 back exactly as in carbon-lenovo2-before.csv. -DryRun only prints. Does NOT reinstall the removed Store app (reinstall from the Microsoft Store / Lenovo). ASCII only.
param([string]$Csv = 'C:\HvTest\prep\carbon-lenovo2-before.csv', [switch]$DryRun)
$ErrorActionPreference = 'Continue'
$snap = Import-Csv $Csv
function Act($msg, [scriptblock]$sb) { if ($DryRun) { "WOULD $msg" } else { try { & $sb; "done: $msg" } catch { "FAILED: $msg : $($_.Exception.Message)" } } }
$mode = @{ '2' = 'Automatic'; '3' = 'Manual'; '4' = 'Disabled' }
foreach ($s in ($snap | Where-Object { $_.kind -eq 'service' })) {
  $n = $s.name; $m = $mode[[string]$s.start]; if (-not $m) { "SKIP $n (unknown start '$($s.start)')"; continue }
  Act "set service $n start type $m (delayed=$($s.delayed))" { Set-Service -Name $n -StartupType $m -ErrorAction Stop; if ($s.delayed -eq '1') { & sc.exe config $n start= delayed-auto | Out-Null } }
  if ($s.state -eq 'Running') { Act "start service $n (was Running)" { Start-Service -Name $n -ErrorAction Stop } }
}
foreach ($t in ($snap | Where-Object { $_.kind -eq 'task' })) {
  $path = (Split-Path $t.name -Parent) + '\'; $nm = Split-Path $t.name -Leaf
  if ($t.enabled -eq 'True') { Act "enable task $($t.name)" { Enable-ScheduledTask -TaskPath $path -TaskName $nm -ErrorAction Stop | Out-Null } } else { "leave task $($t.name) disabled (it was disabled before)" }
}
foreach ($a in ($snap | Where-Object { $_.kind -like 'appx*' })) { "NOT RESTORABLE HERE: $($a.kind) $($a.name) ($($a.image)): reinstall from the Microsoft Store / Lenovo" }

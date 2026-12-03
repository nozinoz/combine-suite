# Mini PC tester: read-only process snapshot to CSV (UTF-8): Id, ParentPid, Name, CpuSec (total processor time), WorkingSetMB, StartTime, plus the snapshot time. Usage: procsnap.ps1 -Out C:\...\procs-before.csv
param([Parameter(Mandatory)][string]$Out)
$now = Get-Date; $par = @{}; Get-CimInstance Win32_Process | ForEach-Object { $par[[int]$_.ProcessId] = $_.ParentProcessId }
Get-Process -ErrorAction SilentlyContinue | ForEach-Object {
  $cpu = $null; $st = $null
  try { $cpu = [math]::Round($_.TotalProcessorTime.TotalSeconds, 3) } catch {}
  try { $st = $_.StartTime.ToString('yyyy-MM-dd HH:mm:ss') } catch {}
  [pscustomobject]@{ Snapshot = $now.ToString('yyyy-MM-dd HH:mm:ss'); Id = $_.Id; ParentPid = $par[[int]$_.Id]; Name = $_.ProcessName; CpuSec = $cpu; WorkingSetMB = [math]::Round($_.WorkingSet64 / 1MB, 1); StartTime = $st }
} | Sort-Object Name, Id | Export-Csv -Path $Out -NoTypeInformation -Encoding UTF8


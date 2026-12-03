# proctrace.ps1 (25 Nov; the WMI start/stop subscription is a SWITCH, default OFF: -Wmi; normal runs = the light 1 s reader + the once-a-minute CPU snapshot only): ONE long-lived PowerShell process, run once; logs every process START and STOP (names only, NO command lines) plus a 1 s light reader. Needs admin rights for the WMI process traces; if refused it writes the refusal to trace-error.txt and stops (it never works around it, never changes any setting).
# Temporary in-session subscriptions only (Register-CimIndicationEvent for Win32_ProcessStartTrace / Win32_ProcessStopTrace): removed when the script ends. No permanent WMI subscription, no audit policy, no registry/policy write, nothing installed. No child processes, no per-event process lookups (lifetimes come from a start-time table kept in memory).
# Output (in -Out): proc-<date>.csv  (t_ms, event, name, pid, ppid, lifetime_s)   and   light-<date>.csv (time, zone, tempC, total CPU, privileged, DPC, interrupt, performance %, frequency)   and   trace-events.txt
param([string]$Out = 'C:\HvTest\trace', [int]$Seconds = 900, [switch]$SelfTest, [int]$SnapEvery = 0, [switch]$Wmi)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
$day = Get-Date -Format 'yyyyMMdd-HHmmss'
$pcsv = Join-Path $Out "proc-$day.csv"; $lcsv = Join-Path $Out "light-$day.csv"; $log = Join-Path $Out 'trace-events.txt'; $err = Join-Path $Out 'trace-error.txt'
function L($m) { ('{0} {1}' -f (Get-Date -Format 'HH:mm:ss.fff'), $m) | Add-Content $log }
Remove-Item $err -ErrorAction SilentlyContinue
$t0 = Get-Date; $cpu0 = (Get-Process -Id $PID).TotalProcessorTime.TotalSeconds
L ("proctrace start; admin={0}; PID {1}" -f ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator), $PID)
try {
  if ($Wmi -and -not $SelfTest) {
  [void](Register-CimIndicationEvent -Query 'SELECT * FROM Win32_ProcessStartTrace' -SourceIdentifier 'hvStart')
  [void](Register-CimIndicationEvent -Query 'SELECT * FROM Win32_ProcessStopTrace' -SourceIdentifier 'hvStop')
  }
} catch {
  ('REFUSED: ' + $_.Exception.Message) | Set-Content $err; L ('REFUSED: ' + $_.Exception.Message)
  Get-EventSubscriber -ErrorAction SilentlyContinue | Unregister-Event -ErrorAction SilentlyContinue
  exit 4
}
$ErrorActionPreference = 'Continue'
't_ms,event,name,pid,ppid,lifetime_s' | Set-Content $pcsv
# light reader counters (created once)
function PC($cat, $name, $inst) { try { $c = New-Object System.Diagnostics.PerformanceCounter($cat, $name, $inst, $true); [void]$c.NextValue(); return $c } catch { return $null } }
function CtrVal($c) { if ($null -ne $c) { try { return [string][math]::Round($c.NextValue(), 1) } catch { return '' } } else { return '' } }
$tz = @(); try { $cat = New-Object System.Diagnostics.PerformanceCounterCategory('Thermal Zone Information'); foreach ($i in $cat.GetInstanceNames()) { $tz += (PC 'Thermal Zone Information' 'Temperature' $i) } } catch {}
$cTot = PC 'Processor' '% Processor Time' '_Total'; $cPriv = PC 'Processor' '% Privileged Time' '_Total'; $cDpc = PC 'Processor' '% DPC Time' '_Total'; $cInt = PC 'Processor' '% Interrupt Time' '_Total'
$cPerf = PC 'Processor Information' '% Processor Performance' '_Total'; $cFreq = PC 'Processor Information' 'Processor Frequency' '_Total'
'time,zone,tempC,total_cpu_pct,privileged_pct,dpc_pct,interrupt_pct,performance_pct,freq_mhz' | Set-Content $lcsv
$snapCsv = Join-Path $Out "procsnap-$day.csv"; if ($SnapEvery -gt 0) { 'time,name,pid,cpu_s,ws_mb,company' | Set-Content $snapCsv }; $lastSnap = Get-Date '2000-01-01'; $coCache = @{}
$starts = @{}; $rows = New-Object System.Collections.Generic.List[string]
$end = $t0.AddSeconds($Seconds); $zoneName = ''
L ('WMI process start/stop subscription: {0}; ready {1:N2} s after start; tracer used {2:N2} CPU-seconds so far' -f $(if ($Wmi) { 'ON' } else { 'OFF (default: it costs CPU in WmiPrvSE; use -Wmi only for the question what starts)' }), ((Get-Date) - $t0).TotalSeconds, ((Get-Process -Id $PID).TotalProcessorTime.TotalSeconds - $cpu0))
while ((Get-Date) -lt $end) {
  $tick = Get-Date
  if ($SelfTest -and ((Get-Date).Second % 3 -eq 0)) { $fp = Get-Random -Minimum 5000 -Maximum 9000; [void](New-Event -SourceIdentifier 'hvStart' -MessageData ([pscustomobject]@{ ProcessName = 'selftest.exe'; ProcessID = $fp; ParentProcessID = 1 })); Start-Sleep -Milliseconds 300; [void](New-Event -SourceIdentifier 'hvStop' -MessageData ([pscustomobject]@{ ProcessName = 'selftest.exe'; ProcessID = $fp; ParentProcessID = 1 })) }
  foreach ($e in @(Get-Event -ErrorAction SilentlyContinue)) {
    $n = if ($e.MessageData) { $e.MessageData } else { $e.SourceEventArgs.NewEvent }
    if ($e.SourceIdentifier -eq 'hvStart') { $starts[[int]$n.ProcessID] = [datetime]::Now; $rows.Add(('{0},start,{1},{2},{3},' -f $e.TimeGenerated.ToString('HH:mm:ss.fff'), $n.ProcessName, $n.ProcessID, $n.ParentProcessID)) }
    elseif ($e.SourceIdentifier -eq 'hvStop') { $life = ''; if ($starts.ContainsKey([int]$n.ProcessID)) { $life = '{0:N2}' -f ([datetime]::Now - $starts[[int]$n.ProcessID]).TotalSeconds; $starts.Remove([int]$n.ProcessID) }; $rows.Add(('{0},stop,{1},{2},{3},{4}' -f $e.TimeGenerated.ToString('HH:mm:ss.fff'), $n.ProcessName, $n.ProcessID, $n.ParentProcessID, $life)) }
    Remove-Event -EventIdentifier $e.EventIdentifier -ErrorAction SilentlyContinue
  }
  if ($rows.Count) { Add-Content $pcsv $rows; $rows.Clear() }
  if ($SnapEvery -gt 0 -and (((Get-Date) - $lastSnap).TotalSeconds -ge $SnapEvery)) { $lastSnap = Get-Date; $hh = Get-Date -Format 'HH:mm:ss'; $sl2 = New-Object System.Collections.Generic.List[string]
    foreach ($q in Get-Process) { $cs = ''; $co = ''; try { $cs = [math]::Round($q.TotalProcessorTime.TotalSeconds, 2) } catch {}; try { $k = $q.ProcessName; if (-not $coCache.ContainsKey($k)) { $coCache[$k] = [string]$q.Company }; $co = $coCache[$k] } catch {}; $sl2.Add(('{0},{1},{2},{3},{4},"{5}"' -f $hh, $q.ProcessName, $q.Id, $cs, [math]::Round($q.WorkingSet64 / 1MB, 1), $co)) }
    Add-Content $snapCsv $sl2 }
  $bv = 0; foreach ($c in $tz) { if ($c) { $v = $c.NextValue(); if ($v -gt $bv) { $bv = $v; $zoneName = $c.InstanceName } } }
  $line = '{0},{1},{2},{3},{4},{5},{6},{7},{8}' -f (Get-Date -Format 'HH:mm:ss'), $zoneName, $(if ($bv -gt 0) { [int][math]::Round($bv - 273.15) } else { '' }), $(CtrVal $cTot), $(CtrVal $cPriv), $(CtrVal $cDpc), $(CtrVal $cInt), $(CtrVal $cPerf), $(CtrVal $cFreq)
  Add-Content $lcsv $line
  $sl = 1000 - ((Get-Date) - $tick).TotalMilliseconds; if ($sl -gt 20) { Start-Sleep -Milliseconds ([int]$sl) }
}
Get-EventSubscriber -ErrorAction SilentlyContinue | Where-Object { $_.SourceIdentifier -in 'hvStart', 'hvStop' } | Unregister-Event -ErrorAction SilentlyContinue
L ('proctrace end; subscriptions removed; tracer used {0:N2} CPU-seconds in {1:N0} s' -f ((Get-Process -Id $PID).TotalProcessorTime.TotalSeconds - $cpu0), ((Get-Date) - $t0).TotalSeconds)

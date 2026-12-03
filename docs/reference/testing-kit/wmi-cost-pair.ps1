# wmi-cost-pair.ps1 (25 Nov): what does the WMI process-trace itself cost? 5 min with ONLY a 1 s light reader (phase A), then 5 min with the reader plus the Win32_ProcessStartTrace/StopTrace subscriptions (phase B). Read-only apart from the temporary in-session subscriptions (removed at the end). ASCII only.
param([int]$Seconds = 300)
$ErrorActionPreference = 'SilentlyContinue'
$me = $PID
function WmiCpu() { $h = @{}; Get-Process WmiPrvSE | ForEach-Object { try { $h[$_.Id] = $_.TotalProcessorTime.TotalSeconds } catch {} }; return $h }
function Phase($label, $trace) {
  if ($trace) { [void](Register-CimIndicationEvent -Query 'SELECT * FROM Win32_ProcessStartTrace' -SourceIdentifier 'hvS'); [void](Register-CimIndicationEvent -Query 'SELECT * FROM Win32_ProcessStopTrace' -SourceIdentifier 'hvP') }
  $w0 = WmiCpu; $own0 = (Get-Process -Id $me).TotalProcessorTime.TotalSeconds; $cpu = New-Object System.Collections.Generic.List[double]; $tmp = New-Object System.Collections.Generic.List[double]; $ev = 0
  $end = (Get-Date).AddSeconds($Seconds)
  while ((Get-Date) -lt $end) { $t = Get-Date
    $s = (Get-Counter '\Processor Information(_Total)\% Processor Time', '\Thermal Zone Information(*)\Temperature' -ErrorAction SilentlyContinue).CounterSamples
    foreach ($x in $s) { if ($x.Path -like '*% processor time') { $cpu.Add($x.CookedValue) } elseif ($x.Path -like '*thermal zone*') { $tmp.Add($x.CookedValue - 273.15) } }
    if ($trace) { foreach ($e in @(Get-Event)) { $ev++; Remove-Event -EventIdentifier $e.EventIdentifier } }
    $sl = 1000 - ((Get-Date) - $t).TotalMilliseconds; if ($sl -gt 20) { Start-Sleep -Milliseconds ([int]$sl) } }
  $w1 = WmiCpu; $d = 0.0; foreach ($k in $w1.Keys) { if ($w0.ContainsKey($k)) { $d += $w1[$k] - $w0[$k] } else { $d += $w1[$k] } }
  $own = (Get-Process -Id $me).TotalProcessorTime.TotalSeconds - $own0
  if ($trace) { Get-EventSubscriber | Where-Object { $_.SourceIdentifier -in 'hvS', 'hvP' } | Unregister-Event }
  "{0}: {1} s; WmiPrvSE CPU delta {2:N1} s ({3:N1}% of one core); total CPU mean {4:N1}% max {5:N1}%; temp mean {6:N1} C max {7:N1} C; this script's own CPU {8:N1} s; events seen {9}" -f $label, $Seconds, $d, (100 * $d / $Seconds), ($cpu | Measure-Object -Average).Average, ($cpu | Measure-Object -Maximum).Maximum, ($tmp | Measure-Object -Average).Average, ($tmp | Measure-Object -Maximum).Maximum, $own, $ev
}
"start " + (Get-Date -Format HH:mm:ss) + "; DJ apps: " + (@(Get-Process | Where-Object { $_.ProcessName -match 'harvesta_pro|Traktor|rekordbox|Serato|Mixxx' }).Count)
Phase 'A reader only' $false
Phase 'B reader + WMI process trace' $true
"end " + (Get-Date -Format HH:mm:ss) + "; subscriptions left: " + @(Get-EventSubscriber).Count

# pair.ps1 (25 Nov): the proof pair in ONE session: 5 min with ONLY the light 1 s reader + once-a-minute snapshot (no WMI subscription), then 5 min with the WMI process trace added. Reports WmiPrvSE and total CPU for each.
param([string]$Dir = 'C:\HvTest\trace', [int]$Seconds = 300)
$a = Join-Path $Dir 'pairA'; $b = Join-Path $Dir 'pairB'; New-Item -ItemType Directory -Force $a, $b | Out-Null
$pa = Start-Process powershell -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Dir 'proctrace.ps1'), '-Out', $a, '-Seconds', $Seconds, '-SnapEvery', 30) -PassThru -WindowStyle Hidden -Wait
Start-Sleep 20
$pb = Start-Process powershell -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Dir 'proctrace.ps1'), '-Out', $b, '-Seconds', $Seconds, '-SnapEvery', 30, '-Wmi') -PassThru -WindowStyle Hidden -Wait
'pair done ' + (Get-Date -Format HH:mm:ss) + '; helpers left: ' + @(Get-Process -Id $pa.Id, $pb.Id -ErrorAction SilentlyContinue).Count | Set-Content (Join-Path $Dir 'pair-done.txt')

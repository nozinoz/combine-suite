# hvmon-dry-check.ps1 (27 Nov): DRY CHECK of hvmon v4's stop rules with DUMMY processes and a FAKE zone file. NO Harvesta, NO real heat, safe on the Mini PC (and nowhere else needed). Own pids only (every dummy pid is recorded and only those are stopped).
# Run:  powershell -NoProfile -ExecutionPolicy Bypass -File hvmon-dry-check.ps1 [-Kit <folder with hvmon.ps1>] [-Base <work folder>]
# Proves (PASS/FAIL lines, also written to <Base>\dry-result.txt): S1 normal zone = nothing stopped; S2 HARD STOP applies in the first second after a launch (97 C for 3 s kills the dummy, no 90 s ignore); S3 a 2 s spike at 97 C stops nothing; S4 93 C+ for 10 s logs PLAIN CLOSE for the own pid; S5 NO VALID ZONE (empty file) for more than 5 s = FAIL CLOSED and the dummy is stopped; S6 a pid NOT in the pids file is never touched.
param([string]$Kit = (Split-Path -Parent $MyInvocation.MyCommand.Path), [string]$Base = ('C:\HvCapture\dry-hvmon-' + (Get-Date -Format 'yyyyMMdd-HHmmss')))
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Base | Out-Null
$fake = Join-Path $Base 'fake-zone.txt'; $pids = Join-Path $Base 'pids.txt'; $hvout = Join-Path $Base 'hv'; $res = Join-Path $Base 'dry-result.txt'
Remove-Item $res -ErrorAction SilentlyContinue; Set-Content $pids ''; Set-Content $fake '50'
function DryLog($m) { $l = '{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m; Add-Content $res $l; $l }
$own = @()
function Dummy([switch]$Listed) { $p = Start-Process powershell -ArgumentList '-NoProfile', '-Command', 'Start-Sleep 600' -PassThru -WindowStyle Hidden; $script:own += $p.Id; if ($Listed) { Add-Content $pids $p.Id }; return $p }
function Alive($p) { [bool](Get-Process -Id $p.Id -ErrorAction SilentlyContinue) }
function Events { if (Test-Path (Join-Path $hvout 'events.txt')) { Get-Content (Join-Path $hvout 'events.txt') } else { @() } }
$hv = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Kit 'hvmon.ps1'), '-Out', $hvout, '-NoApp', '-NoAppSeconds', '300', '-SettleSec', '0', '-FakeZoneFile', $fake, '-PidsFile', $pids, '-ProcName', 'powershell' -PassThru -WindowStyle Hidden
$own += $hv.Id
$g0 = Get-Date; while (((Get-Date) - $g0).TotalSeconds -lt 60 -and -not ((Events) -match 'no-app watch')) { Start-Sleep 1 }   # the cool-down gate must have passed at 50 C before any scenario starts (else the scenarios race the gate)
Start-Sleep 2; DryLog ('hvmon pid ' + $hv.Id + ' started; events: ' + ((Events) -join ' | ').Substring(0, [math]::Min(200, ((Events) -join ' | ').Length)))
$fail = 0
# S6 first: an UNLISTED dummy must survive everything
$unl = Dummy; DryLog ('S6 unlisted dummy pid ' + $unl.Id + ' (never in the pids file)')
# S1
$d1 = Dummy -Listed; Set-Content $fake '80'; Start-Sleep 5
if (Alive $d1) { DryLog 'S1 PASS: 80 C: listed dummy alive' } else { DryLog 'S1 FAIL: dummy gone at 80 C'; $fail++ }
# S3 short spike
Set-Content $fake '97'; Start-Sleep 2; Set-Content $fake '60'; Start-Sleep 3
if (Alive $d1) { DryLog 'S3 PASS: 2 s spike at 97 C stopped nothing' } else { DryLog 'S3 FAIL: a 2 s spike killed the dummy'; $fail++ }
# S2 hard stop from the first second: a NEW dummy listed, zone already 97
Set-Content $fake '97'; $d2 = Dummy -Listed; Start-Sleep 7
if (-not (Alive $d2)) { DryLog 'S2 PASS: 97 C held 3 s killed the new dummy within 7 s of its listing (no start-up ignore window)' } else { DryLog 'S2 FAIL: the dummy survived 97 C'; $fail++ }
Set-Content $fake '60'; Start-Sleep 2
if ((Events) -match 'HARD STOP of own pid') { DryLog 'S2 event: ' + (((Events) | Where-Object { $_ -match 'HARD STOP' } | Select-Object -First 1)) } else { DryLog 'S2 FAIL: no HARD STOP event'; $fail++ }
# S4 plain close
$d4 = Dummy -Listed; Set-Content $fake '94'; Start-Sleep 13; Set-Content $fake '60'; Start-Sleep 2
if ((Events) -match 'PLAIN CLOSE of own pid') { DryLog ('S4 PASS: 94 C for 10 s logged PLAIN CLOSE: ' + (((Events) | Where-Object { $_ -match 'PLAIN CLOSE' } | Select-Object -First 1))) } else { DryLog 'S4 FAIL: no PLAIN CLOSE event'; $fail++ }
DryLog ('S4 note: the hidden dummy has no window, so CloseMainWindow is only requested (dummy alive: ' + (Alive $d4) + ')')
# S5 fail closed
$d5 = Dummy -Listed; Set-Content $fake ''; Start-Sleep 9
if (-not (Alive $d5)) { DryLog 'S5 PASS: empty zone for more than 5 s stopped the listed dummy (fail closed)' } else { DryLog 'S5 FAIL: dummy alive with no valid zone'; $fail++ }
if ((Events) -match 'FAIL CLOSED') { DryLog ('S5 event: ' + (((Events) | Where-Object { $_ -match 'FAIL CLOSED' } | Select-Object -First 1))) } else { DryLog 'S5 FAIL: no FAIL CLOSED event'; $fail++ }
Set-Content $fake '50'; Start-Sleep 2
if (Alive $unl) { DryLog 'S6 PASS: the unlisted dummy was never touched' } else { DryLog 'S6 FAIL: the unlisted dummy was stopped'; $fail++ }
# S7 (v5, 27 Nov): the HARD TIME CAP. A second hvmon (own pid) with -MaxRunSec 12 in multi-pid mode, zone 50 (cool): a listed dummy must be closed/stopped by the cap itself and hvmon must EXIT, with a 'TIME CAP' event.
$hvout7 = Join-Path $Base 'hv7'; $pids7 = Join-Path $Base 'pids7.txt'; Set-Content $pids7 ''; Set-Content $fake '50'
$hv7 = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Kit 'hvmon.ps1'), '-Out', $hvout7, '-NoApp', '-NoAppSeconds', '300', '-SettleSec', '0', '-FakeZoneFile', $fake, '-PidsFile', $pids7, '-ProcName', 'powershell', '-MaxRunSec', '12', '-CapGraceSec', '4' -PassThru -WindowStyle Hidden
$own += $hv7.Id; $g7 = Get-Date; while (((Get-Date) - $g7).TotalSeconds -lt 60 -and -not ((Test-Path (Join-Path $hvout7 'events.txt')) -and ((Get-Content (Join-Path $hvout7 'events.txt')) -match 'no-app watch'))) { Start-Sleep 1 }; Start-Sleep 1
$d7 = Dummy; Add-Content $pids7 $d7.Id; $t7 = Get-Date
while (((Get-Date) - $t7).TotalSeconds -lt 30 -and ((Alive $d7) -or (Alive $hv7))) { Start-Sleep 1 }
$ev7 = if (Test-Path (Join-Path $hvout7 'events.txt')) { (Get-Content (Join-Path $hvout7 'events.txt')) -join ' | ' } else { '' }
if (-not (Alive $d7) -and -not (Alive $hv7) -and $ev7 -match 'TIME CAP') { DryLog ('S7 PASS: the time cap closed/stopped the listed dummy and hvmon exited by itself within ' + [int]((Get-Date) - $t7).TotalSeconds + ' s: ' + (($ev7 -split ' \| ' | Where-Object { $_ -match 'TIME CAP' } | Select-Object -First 2) -join ' / ')) } else { DryLog ("S7 FAIL: dummy alive=" + (Alive $d7) + " hvmon alive=" + (Alive $hv7) + "; events: $ev7"); $fail++ }
# end: stop hvmon, remove own dummies (own pids only)
New-Item (Join-Path $hvout 'SAMP-STOP') -ItemType File -Force | Out-Null; Start-Sleep 3
foreach ($id in $own) { if (Get-Process -Id $id -ErrorAction SilentlyContinue) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue } }
Start-Sleep 2; $left = @($own | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }); if ($left.Count) { DryLog ('END PROOF FAIL: own pid(s) still alive: ' + ($left -join ',')); $fail++ } else { DryLog ('END PROOF PASS: every pid this check started is gone (' + (($own | Sort-Object) -join ',') + ')') }
DryLog ("RESULT: " + $(if ($fail -eq 0) { 'ALL PASS' } else { "$fail FAIL" }) + "; work folder $Base; all events:")
Events | ForEach-Object { DryLog ('  ' + $_) }

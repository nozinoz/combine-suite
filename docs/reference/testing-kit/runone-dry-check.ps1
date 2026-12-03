# runone-dry-check.ps1 (27 Nov 2026): DRY CHECK of runone.ps1 v2 (hard time cap, heat stops, ONE connection / lock, precondition line first, end proof) with a DUMMY app and a FAKE zone file. NO Harvesta, NO real heat. For the MINI PC tester only (never the Yoga, never the Carbon): it needs a signed-in user on this machine, because launch-own starts the dummy through an interactive task exactly like the real run.
# The dummy is a renamed COPY of powershell.exe called hvdummy.exe (own folder under C:\HvCapture), sleeping 15 min; hvmon and runone are told its name, so nothing named harvesta_pro is ever started or touched.
# Run:  powershell -NoProfile -ExecutionPolicy Bypass -File runone-dry-check.ps1 [-Kit <folder with runone.ps1>] [-Work <work folder>]
# Cases (each is one runone.ps1 start; PASS/FAIL lines also go to <Work>\dry-result.txt):
#  R1 normal end        zone 50, duration 20 s            -> exit 0, line 1 of the result is PRECONDITION, END PROOF says CLEAN, dummy and hvmon pids gone, no guard events
#  R2 heat hard stop    97 C after the launch             -> exit 7, hard stop within about 10 s, CLEAN
#  R3 hard time cap     duration 600 s but cap 25 s       -> exit 11, TIME CAP line, run over within about 90 s, CLEAN
#  R4 no valid zone     empty zone file after the launch  -> exit 7 (fail closed), CLEAN
#  R5 hvmon killed      the exact hvmon pid is stopped    -> exit 7 ("hvmon is gone"), the dummy is stopped too, CLEAN
#  R6 ONE run at a time a second start with the same Base -> exit 12 with its own refusal file (PRECONDITION first), the first run is not disturbed (exit 0, its result file still starts with PRECONDITION)
#  R7 not cooled        zone 80 C, gate limit 1 min       -> exit 5, no dummy started, CLEAN (hvmon gone)
# Every case ends with the independent proof (this script, not runone): the exact dummy pid and the exact hvmon pid taken from the result file are not running any more.
param([string]$Kit = (Split-Path -Parent $MyInvocation.MyCommand.Path), [string]$Work = ('C:\HvCapture\dry-runone-' + (Get-Date -Format 'yyyyMMdd-HHmmss')))
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Work | Out-Null
$resf = Join-Path $Work 'dry-result.txt'; Remove-Item $resf -ErrorAction SilentlyContinue
function DryLog($m) { $l = '{0} {1}' -f (Get-Date -Format 'HH:mm:ss'), $m; Add-Content $resf $l; $l }
$dummy = Join-Path $Work 'hvdummy.exe'; Copy-Item (Join-Path $PSHOME 'powershell.exe') $dummy -Force
$fake = Join-Path $Work 'fake-zone.txt'
$allPids = New-Object System.Collections.ArrayList
$fail = 0
function Start-Case([string]$Name, [int]$Dur, [int]$Max, [int]$GateMin = 20, [string]$Base = '') {
  if (-not $Base) { $Base = Join-Path $Work $Name }
  New-Item -ItemType Directory -Force $Base | Out-Null
  $a = '-NoProfile -ExecutionPolicy Bypass -File "{0}" -Exe "{1}" -Args2 "-NoProfile -Command Start-Sleep 900" -Data "{2}" -Note "{3}" -Base "{4}" -Kit "{5}" -Out "{6}" -DurationSec {7} -MaxRunSec {8} -ResumeMinutes 0 -ProcName hvdummy -FakeZoneFile "{9}" -SettleSec 0 -GateMaxMin {10} -SensorNote "dry check: fake zone file"' -f (Join-Path $Kit 'runone.ps1'), $dummy, (Join-Path $Work 'data'), (Join-Path $Work 'note'), $Base, $Kit, (Join-Path $Base 'hv'), $Dur, $Max, $fake, $GateMin
  $p = Start-Process powershell -ArgumentList $a -PassThru -WindowStyle Hidden; [void]$allPids.Add($p.Id)
  return [pscustomobject]@{ P = $p; Base = $Base; Res = (Join-Path $Base 'runone-result.txt') }
}
function Res($c) { if (Test-Path $c.Res) { @(Get-Content $c.Res) } else { @() } }
function WaitFor($c, [string]$Pattern, [int]$Sec = 90) { $t0 = Get-Date; while (((Get-Date) - $t0).TotalSeconds -lt $Sec) { if ((Res $c) -match $Pattern) { return $true }; if ($c.P.HasExited) { return [bool]((Res $c) -match $Pattern) }; Start-Sleep 1 }; return $false }
function WaitEnd($c, [int]$Sec = 150) { $null = $c.P.WaitForExit($Sec * 1000); if (-not $c.P.HasExited) { Stop-Process -Id $c.P.Id -Force -ErrorAction SilentlyContinue; return 'TIMEOUT' }; return $c.P.ExitCode }
function PidsGone($c) {   # independent proof: the exact pids named in the result file are not running
  $txt = (Res $c) -join "`n"; $ids = @(); foreach ($m in [regex]::Matches($txt, 'started pid (\d+)')) { $ids += [int]$m.Groups[1].Value }; foreach ($m in [regex]::Matches($txt, 'hvmon pid (\d+)')) { $ids += [int]$m.Groups[1].Value }
  $alive = @($ids | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }); foreach ($i in $ids) { [void]$allPids.Add($i) }
  return [pscustomobject]@{ Ids = $ids; Alive = $alive }
}
function Check($name, $c, $exit, $wantExit, [string[]]$wantText) {
  $r = Res $c; $txt = $r -join "`n"; $g = PidsGone $c; $ok = $true; $why = @()
  if ($exit -ne $wantExit) { $ok = $false; $why += "exit $exit (wanted $wantExit)" }
  if (-not ($r.Count -and $r[0] -match '^PRECONDITION:')) { $ok = $false; $why += 'line 1 is not PRECONDITION' }
  foreach ($w in $wantText) { if ($txt -notmatch $w) { $ok = $false; $why += "missing /$w/" } }
  if ($g.Alive.Count) { $ok = $false; $why += ('pid(s) still alive: ' + ($g.Alive -join ',')) }
  if ($ok) { DryLog ("$name PASS: exit $exit; pids checked gone: " + ($g.Ids -join ',')) } else { DryLog ("$name FAIL: " + ($why -join '; ')); DryLog ('  result file: ' + ($r -join ' | ')); $script:fail++ }
}
# preflight: a signed-in user is needed (launch-own refuses otherwise)
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { DryLog 'BLOCKED: no explorer.exe (nobody is signed in on this machine): launch-own would refuse. Dry check NOT run.'; exit 4 }
DryLog ("start; kit $Kit; work $Work; dummy $dummy")
# R1
Set-Content $fake '50'; $c = Start-Case 'R1' 20 140; $e = WaitEnd $c 160
Check 'R1 normal end' $c $e 0 @('CLEAN:', 'sshd processes at the end', 'GUARD EVENTS in hvmon events.txt: none', 'gate: OK')
# R2
Set-Content $fake '50'; $c = Start-Case 'R2' 120 240
if (WaitFor $c 'launch: started pid' 90) { Start-Sleep 3; Set-Content $fake '97' }
$e = WaitEnd $c 120; Set-Content $fake '50'
Check 'R2 heat hard stop' $c $e 7 @('CLEAN:', 'HARD STOP')
# R3
Set-Content $fake '50'; $t3 = Get-Date; $c = Start-Case 'R3' 600 25; $e = WaitEnd $c 160; $dt3 = [int]((Get-Date) - $t3).TotalSeconds
Check 'R3 hard time cap' $c $e 11 @('CLEAN:', 'TIME CAP')
if ($dt3 -gt 100) { DryLog "R3 FAIL: the run took $dt3 s with a 25 s cap"; $fail++ } else { DryLog "R3 note: the whole run (gate + 25 s cap + end proof) took $dt3 s" }
# R4
Set-Content $fake '50'; $c = Start-Case 'R4' 120 240
if (WaitFor $c 'launch: started pid' 90) { Start-Sleep 12; Set-Content $fake '' }
$e = WaitEnd $c 120; Set-Content $fake '50'
Check 'R4 no valid zone' $c $e 7 @('CLEAN:', 'FAIL CLOSED')
# R5
Set-Content $fake '50'; $c = Start-Case 'R5' 120 240
if (WaitFor $c 'launch: started pid' 90) { Start-Sleep 4; $hvp = $null; foreach ($l in (Res $c)) { if ($l -match 'hvmon pid (\d+)') { $hvp = [int]$Matches[1] } }; if ($hvp) { DryLog "R5: stopping the exact hvmon pid $hvp (started by this check's runone)"; Stop-Process -Id $hvp -Force -ErrorAction SilentlyContinue } }
$e = WaitEnd $c 120
Check 'R5 hvmon killed' $c $e 7 @('CLEAN:', 'hvmon is gone')
# R6
Set-Content $fake '50'; $a1 = Start-Case 'R6' 40 160
if (WaitFor $a1 'launch: started pid' 90) {
  $b = Start-Case 'R6b' 10 100 20 $a1.Base; $eb = WaitEnd $b 60; $ref = @(Get-ChildItem $a1.Base -Filter 'runone-refused-*.txt' -ErrorAction SilentlyContinue)
  $refTxt = if ($ref.Count) { @(Get-Content $ref[0].FullName) } else { @() }
  if ($eb -eq 12 -and $refTxt.Count -ge 2 -and $refTxt[0] -match '^PRECONDITION:' -and ($refTxt -join ' ') -match 'REFUSED') { DryLog 'R6 PASS (second start): exit 12, own refusal file with PRECONDITION first' } else { DryLog "R6 FAIL (second start): exit $eb; refusal files $($ref.Count); text: $($refTxt -join ' | ')"; $fail++ }
} else { DryLog 'R6 FAIL: the first run never launched'; $fail++ }
$e = WaitEnd $a1 120
Check 'R6 first run undisturbed' $a1 $e 0 @('CLEAN:')
# R7
Set-Content $fake '80'; $c = Start-Case 'R7' 20 140 1; $e = WaitEnd $c 160; Set-Content $fake '50'
Check 'R7 not cooled' $c $e 5 @('CLEAN:', 'NOT STARTED')
if ((Res $c) -match 'launch:') { DryLog 'R7 FAIL: a launch happened although the gate was not OK'; $fail++ }
# end proof of this script: nothing named hvdummy left (only pids this check recorded are ever stopped)
$left = @(Get-Process hvdummy -ErrorAction SilentlyContinue | Where-Object { $allPids -contains $_.Id })
foreach ($p in $left) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
$other = @(Get-Process hvdummy -ErrorAction SilentlyContinue)
if ($left.Count -or $other.Count) { DryLog ('END FAIL: hvdummy processes left: ' + (($left + $other | ForEach-Object { $_.Id } | Sort-Object -Unique) -join ',')); $fail++ } else { DryLog 'END PROOF PASS: no hvdummy process is running' }
DryLog ('RESULT: ' + $(if ($fail -eq 0) { 'ALL PASS' } else { "$fail FAIL" }) + "; work folder $Work")

# POWER SETTINGS ONLY, authorised by the user via Strategy/Packaging on 23 Nov 2026 ("you can manipulate the Yoga's power settings as you see fit").
# 25 Nov: NO registry access at all (the 23 Nov version read and DELETED HKCU PushNotifications ToastEnabled, a value the app never touches). Power-scheme values only, via powercfg.
# Puts the eight DJ-mode power values of scheme 381b4222 back to the known-normal values in run N's power-after file, applies the scheme.
$ErrorActionPreference = 'Stop'
$scheme = '381b4222-f694-41f0-9685-ff5bb260df2e'
$basePath = 'C:\HvTest\gen\hv192N\power-after-hv192N.txt'
$out = 'C:\HvTest\gen\power-restore-log.txt'
$allow = 'Turn off hard disk after', 'Power Saving Mode', 'USB selective suspend setting', 'USB 3 Link Power Mangement', 'Lid close action', 'Link State Power Management', 'Processor energy performance preference policy', 'Minimum processor state'
function Dump {
  $rows = @(); $sub = $null; $set = $null; $name = $null
  foreach ($l in (powercfg /qh $scheme)) {
    if ($l -match 'Subgroup GUID: (\S+)') { $sub = $matches[1] }
    elseif ($l -match 'Power Setting GUID: (\S+)\s+\((.*)\)') { $set = $matches[1]; $name = $matches[2] }
    elseif ($l -match 'Current (AC|DC) Power Setting Index: (\S+)') { $rows += [pscustomobject]@{ Sub = $sub; Set = $set; Name = $name; Kind = $matches[1]; Hex = $matches[2]; Line = "$name $($matches[1])=$($matches[2])" } }
  }
  $rows
}
$base = @(Get-Content $basePath | Select-Object -Skip 1 | Where-Object { $_ -match '=' -and $_ -notmatch '^toasts=' })
$log = @('POWER RESTORE log, ' + (Get-Date -Format s), 'scheme ' + $scheme, 'baseline (known normal) = ' + $basePath, '')
$before = @(Dump)
if ($before.Count -ne $base.Count) { $log += "ABORT: $($before.Count) settings now, $($base.Count) in the baseline; nothing changed"; $log | Set-Content $out; $log; exit 2 }
$log += 'CHANGES (index | name | now -> baseline):'
$changed = 0
for ($i = 0; $i -lt $before.Count; $i++) {
  $r = $before[$i]
  if ($r.Line -ne $base[$i]) {
    $mm = [regex]::Match($base[$i], '^' + [regex]::Escape($r.Name) + ' ' + $r.Kind + '=(\S+)$')
    if (($allow -notcontains $r.Name) -or (-not $mm.Success)) { $log += "  NOT IN THE LIST, left alone: $($r.Line) (baseline: $($base[$i]))"; continue }
    $val = [Convert]::ToInt32($mm.Groups[1].Value, 16)
    $cmd = if ($r.Kind -eq 'AC') { '/setacvalueindex' } else { '/setdcvalueindex' }
    powercfg $cmd $scheme $r.Sub $r.Set $val | Out-Null
    $log += "  $($r.Name) $($r.Kind): $($r.Hex) -> $($mm.Groups[1].Value)   (powercfg $cmd $scheme $($r.Sub) $($r.Set) $val)"
    $changed++
  }
}
powercfg /setactive $scheme | Out-Null
$log += "applied: powercfg /setactive $scheme ($changed values set)"
Start-Sleep 3
$after = @(Dump)
$diff = @(); for ($i = 0; $i -lt $after.Count; $i++) { if ($after[$i].Line -ne $base[$i]) { $diff += "  $($after[$i].Line)  (baseline: $($base[$i]))" } }
$log += ''; $log += "AFTER: $($diff.Count) differing lines against run N's power-after file (expect 0)"; $log += $diff
$log += ''; $log += 'SIDE BY SIDE (changed rows only): name | before | after'
for ($i = 0; $i -lt $before.Count; $i++) { if ($before[$i].Hex -ne $after[$i].Hex) { $log += ('  {0} {1} | {2} | {3}' -f $before[$i].Name, $before[$i].Kind, $before[$i].Hex, $after[$i].Hex) } }
$log | Set-Content $out
$log

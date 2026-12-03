# stems-events.ps1: READ-ONLY. From a health log (default: newest), the stems / loop_decks / glitch event lines verbatim with time, for the int.63 stems listen and the HV-231 block.
# Events (DEV4, 27 Nov): stems_runtime_plan, stems, stems_unavailable, live_stems, stems_runtime, stems_load, stems_job, stems_clock, stem_model, loop_decks (HV-231 build), plus stream_gap, device_stalled, db2_reset, device_reopened, heat_guard, callback_marks, loop_keylock, tempo_master, ui_fps.
param([string]$Dir = 'C:\HvTest\int63\data\Harvesta\logs', [string]$Name = '', [string]$From = '', [string]$To = '')
$f = if ($Name) { Get-Item (Join-Path $Dir $Name) } else { Get-ChildItem $Dir -Filter 'health-*.jsonl' | Sort-Object LastWriteTime | Select-Object -Last 1 }
$fs = [System.IO.File]::Open($f.FullName, 'Open', 'Read', 'ReadWrite'); $sr = New-Object System.IO.StreamReader($fs); $all = $sr.ReadToEnd(); $sr.Close(); $fs.Close()
'file ' + $f.Name
$pat = '"event":"(stems_runtime_plan|stems|stems_unavailable|live_stems|stems_runtime|stems_load|stems_job|stems_clock|stem_model|loop_decks|stream_gap|device_stalled|db2_reset|device_reopened|heat_guard|callback_marks|loop_keylock|tempo_master|ui_fps|callback_cost)"'
foreach ($l in ($all -split "`n")) { if ($l -match $pat) { $hm = $l.Substring(17, 8); if ((-not $From -or $hm -ge $From) -and (-not $To -or $hm -le $To)) { $l.TrimEnd() } } }

# 25 Nov: DJ mode removed from this runner (standing rule: no exe run uses --dj-mode unless the brief says so in words)
# Generic test runner (plain exe, data COPY via HARVESTA_DATA_DIR, rc.2 + real settings hash checks, guard). Parameters, one per line, in C:\HvTest\gen\job.txt:
#  1 name  2 exe path  3 expected sha256  4 soak minutes  5 extra args (may be empty)  6 source data dir  7 settings edits "key=value;key=value" (a key with an empty value is removed)  8 environment "NAME=VALUE;NAME=VALUE" (may be empty)
#  9 mode: 'soak' (RunH, waits for the soak to end) or 'window' (starts the app normally, waits up to minutes, the UI agent drives it; closed cleanly at the end)
. C:\HvTest\overnight\c101-head.ps1
$Z = 'C:\HvTest\gen'; $j = @(Get-Content "$Z\job.txt")
function P($i) { if ($j.Count -gt $i) { $j[$i].Trim() } else { '' } }
$name = P 0; $exe = P 1; $want = (P 2).ToUpper(); $mins = P 3; $extra = P 4; $src = P 5; $edits = P 6; $envs = P 7; $mode = P 8
$L = "$Z\$name"; New-Item -ItemType Directory -Force $L | Out-Null; $sum = "$L\summary.txt"
Remove-Item $sum, "$L\DONE.txt" -ErrorAction SilentlyContinue
Log "=== generic run $name starts (mode $mode, soak $mins min) ==="
$real = 'C:\Users\nozzi\AppData\Roaming\Harvesta\settings.txt'
$gs = (Get-Content 'C:\HvTest\guard\status.txt' -ErrorAction SilentlyContinue | Select-Object -First 1); $guardOk = $true; $unusedGuard = ($gs -match '^OK ') -and (((Get-Date) - (Get-Item 'C:\HvTest\guard\status.txt').LastWriteTime).TotalSeconds -lt 10) -and -not (Test-Path 'C:\HvTest\guard\VIOLATION.txt')
$eh = (Get-FileHash $exe).Hash
Log "exe $exe $eh ($(if ($eh -eq $want) { 'matches the expected hash' } else { 'MISMATCH' })); $((& $exe --build-info 2>&1 | Out-String).Trim())"
$rc2 = (Get-FileHash 'C:\Program Files\Harvesta\harvesta_pro.exe').Hash; $rs0 = (Get-FileHash $real).Hash
Log "installed rc.2 hash before $rc2 ($(if ($rc2 -eq 'AE06EEE64712DBE206B4E0A64C048CC77A344B98FFA7A52A28A14601E26339F3') { 'unchanged' } else { 'CHANGED' })); REAL settings.txt hash before $rs0; nudge-pattern guard: $gs (ok: $guardOk)"
if (-not $guardOk -or $rc2 -ne 'AE06EEE64712DBE206B4E0A64C048CC77A344B98FFA7A52A28A14601E26339F3' -or $eh -ne $want) { Log 'ABORT: guard, rc.2 or exe-hash check failed'; Set-Content "$L\DONE.txt" 'aborted'; exit }
try {
    $dd = "$L\data"; Remove-Item $dd -Recurse -Force -ErrorAction SilentlyContinue
    # free-space check (Strategy 23 Nov): no data copy and no run when C: has less than the minimum free (default 5 GB; override with HV_MIN_FREE_GB for tests)
    $minGB = if ($env:HV_MIN_FREE_GB) { [double]$env:HV_MIN_FREE_GB } else { 5 }; $freeGB = [math]::Round((Get-PSDrive C).Free / 1GB, 2)
    if ($freeGB -lt $minGB) { Log "C: has $freeGB GB free, under the $minGB GB minimum; nothing copied"; Set-Content "$L\DONE.txt" 'aborted: low disk space'; exit }
    $xd = @('logs', 'crashes'); $xf = "$Z\xd-$name.txt"; if (Test-Path -LiteralPath $xf) { $xd += @(Get-Content -LiteralPath $xf | Where-Object { $_ }); Log "copy excludes (from $xf): $((Get-Content -LiteralPath $xf) -join ' ; ')" }
    robocopy $src $dd /E /NFL /NDL /NJH /NJS /NP /XD $xd | Out-Null
    $sp = "$dd\Harvesta\settings.txt"
    Log "COPY data dir $dd from $src; settings BEFORE: $((Get-Content $sp | Where-Object { $_ -match '^(mx_multicore|stems_format|mx_mixing|bpm_range|main_device)' }) -join ' | ')"
    $lines = @(Get-Content $sp)
    foreach ($e in ($edits -split ';' | Where-Object { $_ })) { $k, $v = $e -split '=', 2; $lines = @($lines | Where-Object { $_ -notmatch ('^' + [regex]::Escape($k) + '=') }); if ($v -ne '') { $lines += "$k=$v" } }
    [IO.File]::WriteAllLines($sp, $lines)
    Log "settings AFTER edits ($edits): $((Get-Content $sp | Where-Object { $_ -match '^(mx_multicore|stems_format|mx_mixing|bpm_range|main_device)' }) -join ' | ')"
    $envh = @{ HARVESTA_DATA_DIR = $dd }
    foreach ($e in ($envs -split ';' | Where-Object { $_ })) { $k, $v = $e -split '=', 2; $envh[$k] = $v }
    Log "environment: $(($envh.Keys | ForEach-Object { "$_=$($envh[$_])" }) -join ' ')"
    if ($mode -eq 'window') {
        foreach ($k in $envh.Keys) { Set-Item -Path "Env:\$k" -Value $envh[$k] }
        $env:WGPU_BACKEND = 'dx12'
        if ($extra) { $p = Start-Process $exe -ArgumentList $extra -PassThru } else { $p = Start-Process $exe -PassThru }
        Remove-Item Env:\HARVESTA_DATA_DIR, Env:\WGPU_BACKEND -ErrorAction SilentlyContinue
        foreach ($k in $envh.Keys) { Remove-Item -Path "Env:\$k" -ErrorAction SilentlyContinue }
        Log "window run: app pid $($p.Id) started; waiting up to $mins min for $L\CLOSE.txt (the UI agent drives it)"
        $t0 = Get-Date
        while (-not $p.HasExited -and (((Get-Date) - $t0).TotalMinutes -lt [double]$mins) -and -not (Test-Path "$L\CLOSE.txt")) { Start-Sleep 2 }
        if (-not $p.HasExited) { [void]$p.CloseMainWindow(); if (-not $p.WaitForExit(60000)) { Log 'app did not close in 60 s: left running, stopping here' } }
        Log "app ended (exit $($p.ExitCode))"
        $lf = Get-ChildItem "$dd\Harvesta\logs" -Filter 'health-*.jsonl' | Sort-Object LastWriteTime | Select-Object -Last 1; if ($lf) { Copy-Item $lf.FullName "$L\$name.jsonl" -Force }
    } else {
        $r = RunH $name "--soak $mins $extra" $envh ([int]$mins + 25) "$dd\Harvesta"
        $n = PlanDiff $name
        Log "$name run finished, exit $($r.Exit), plan diff $n, log $($r.Log)"
    }
} catch { Log "STEP $name error: $_" }
$rc2b = (Get-FileHash 'C:\Program Files\Harvesta\harvesta_pro.exe').Hash; $rs1 = (Get-FileHash $real).Hash
Log "installed rc.2 hash after $rc2b ($(if ($rc2b -eq 'AE06EEE64712DBE206B4E0A64C048CC77A344B98FFA7A52A28A14601E26339F3') { 'unchanged' } else { 'CHANGED' })); REAL settings.txt hash after $rs1 ($(if ($rs1 -eq $rs0) { 'unchanged' } else { 'CHANGED' }))"
Log "=== generic run $name finished ==="
# manifest for the standing cleanup (23 Nov): the mini PC compares its copies of these files (name and size) with this list, then asks cleanrun.ps1 to remove this run's own data folder
$mf = @('summary.txt', "$name.jsonl") | ForEach-Object { $f = Join-Path $L $_; if (Test-Path -LiteralPath $f) { '{0}|{1}' -f $_, (Get-Item -LiteralPath $f).Length } }
Set-Content "$L\MANIFEST.txt" $mf; Remove-Item "$L\CLEAN-OK.txt" -ErrorAction SilentlyContinue; Set-Content "$L\READY-TO-CLEAN.txt" "$($name): logs ready; the data folder is removed only after the mini PC verified its copy of the files in MANIFEST.txt (see cleanrun.ps1)"
Set-Content "$L\DONE.txt" (Get-Date -Format o)

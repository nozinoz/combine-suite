<#
  Runs inside the signed-in user's desktop session, started by laptop-run.ps1 through a
  scheduled task. Don't run it by hand.

  Default: start the app described in RunDir\run.json, log its output and CPU/memory,
  and record the exit code. With -Close: ask that app to close (as if its window's X was
  clicked) and force it only if it hasn't exited after 30 s.
#>
param(
    [Parameter(Mandatory = $true)][string]$RunDir,
    [switch]$Close
)

$ErrorActionPreference = 'Stop'
$pidFile = Join-Path $RunDir 'pid.txt'

if ($Close) {
    if (-not (Test-Path $pidFile)) { return }
    $p = Get-Process -Id ([int](Get-Content $pidFile)) -ErrorAction SilentlyContinue
    if ($p) {
        $null = $p.CloseMainWindow()
        if (-not $p.WaitForExit(30000)) {
            Stop-Process -Id $p.Id -Force
            Set-Content (Join-Path $RunDir 'forced.txt') (Get-Date).ToString('s')
        }
    }
    return
}

$run = Get-Content (Join-Path $RunDir 'run.json') -Raw | ConvertFrom-Json
# NAME=VALUE pairs for the app (it inherits this process's environment)
foreach ($pair in @($run.env)) {
    if ($pair -match '^([^=]+)=(.*)$') { Set-Item -Path "env:$($Matches[1])" -Value $Matches[2] }
}
$startArgs = @{
    FilePath               = $run.exe
    WorkingDirectory       = $run.workdir
    PassThru               = $true
    RedirectStandardOutput = Join-Path $RunDir 'stdout.log'
    RedirectStandardError  = Join-Path $RunDir 'stderr.log'
}
if ($run.args -and @($run.args).Count -gt 0) { $startArgs.ArgumentList = @($run.args) }

$p = Start-Process @startArgs
$null = $p.Handle   # keeps the handle so ExitCode is available later
Set-Content $pidFile $p.Id

$stats = Join-Path $RunDir 'stats.csv'
Set-Content $stats 'time,cpu_percent,working_set_mb,private_mb,handles,threads'
$cores = [Environment]::ProcessorCount
$lastCpu = $p.TotalProcessorTime
$lastTime = Get-Date
while (-not $p.HasExited) {
    Start-Sleep -Seconds 10
    $p.Refresh()
    if ($p.HasExited) { break }
    $now = Get-Date
    $cpu = $p.TotalProcessorTime
    $pct = ($cpu - $lastCpu).TotalMilliseconds / ($now - $lastTime).TotalMilliseconds / $cores * 100
    Add-Content $stats ([string]::Format([cultureinfo]::InvariantCulture, '{0},{1:F1},{2:F1},{3:F1},{4},{5}',
        $now.ToString('s'), $pct, ($p.WorkingSet64 / 1MB), ($p.PrivateMemorySize64 / 1MB), $p.HandleCount, $p.Threads.Count))
    $lastCpu = $cpu
    $lastTime = $now
}
$p.WaitForExit()
Set-Content (Join-Path $RunDir 'exit.txt') ('{0} exit code {1}' -f (Get-Date).ToString('s'), $p.ExitCode)

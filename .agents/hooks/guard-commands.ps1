$ErrorActionPreference = 'Stop'

try {
    $raw = [Console]::In.ReadToEnd()
    if ([string]::IsNullOrWhiteSpace($raw)) {
        Write-Output '{"decision":"allow"}'
        exit 0
    }
    $payload = $raw | ConvertFrom-Json
    $cmd = [string]$payload.toolCall.args.CommandLine

    if ($cmd -match '(?i)(harvesta[^\s]*|decks[^\s]*)\.exe["'']?\s+(--help|-h)\b') {
        $resp = @{
            decision = 'deny'
            reason   = 'Blocked: never run --help or -h on Harvesta/DECKS executables. Use --build-info instead.'
        } | ConvertTo-Json -Compress
        Write-Output $resp
        exit 0
    }

    if ($cmd -match '(?i)(^|[;&|(]\s*|&&\s*)(\.\\)?cargo(\.exe)?\s+(\+\S+\s+)?(build|test|check|clippy|run|bench|doc|install)\b' -and $cmd -notmatch '(?i)with-build-slot') {
        $resp = @{
            decision = 'deny'
            reason   = 'Blocked: every cargo build/test/check command on the mini PC must run through C:\HvCapture\tools\with-build-slot.ps1.'
        } | ConvertTo-Json -Compress
        Write-Output $resp
        exit 0
    }

    Write-Output '{"decision":"allow"}'
}
catch {
    Write-Output '{"decision":"allow"}'
}
exit 0

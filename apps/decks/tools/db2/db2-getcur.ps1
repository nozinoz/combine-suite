# DRAFT (HV-032, 6 Nov): never run yet. Running it at a soak stall needs the user's decision
# (through Reqs), then their OK in the dev chat.
#
# Read-only probe for a stalled Xone:DB2: asks the device for the current value of each control
# its driver sets when the stream starts. In the traces of 6 Nov (1.0.2 drill, 1.2.0 restart), the
# start sequence was SET_CONFIGURATION 1, SET_INTERFACE alt 1 on interfaces 0 and 1, 'I' read,
# GET_CUR sampling frequency (endpoint 0x00), SET_CUR sampling frequency on 0x86, 0x05, 0x86,
# 0x05, 0x86, GET_CUR on 0x86, 'I' read, 'I' write 0x32, then CLEAR_FEATURE(ENDPOINT_HALT) on 0x86
# and 0x05. This script sends only reads: 'V' (all 15 bytes, raw, to compare byte for byte with a
# healthy answer), GET_CUR (bmRequestType 0xA2, bRequest 0x81, wValue 0x0100, wLength 3) on 0x86,
# 0x05 and 0x00, the 'I' read (raw), and with -Pitch a GET_CUR of the pitch control (wValue
# 0x0200) on 0x86, where a STALL (a failed request) is the normal "not supported" answer. It
# writes nothing to the device.
#
# Not passive, though: at the stall of 6 Nov 16:39 the stock driver handled each 0x220008 request
# (db2-fwver's 'V' and 'I') by stopping the audio pipes, sending the request, then its own restart:
# SET_CUR rate on 0x86, 0x05, 0x86, GET_CUR, 'I' read, 'I' write 0x32, CLEAR_FEATURE(HALT) on 0x86
# and 0x05, and fresh transfers. The device accepted all of it twice and the stream did not return.
# Expect the same after every request here.
#
#   .\tools\db2\db2-getcur.ps1          # says what it would send, sends nothing
#   .\tools\db2\db2-getcur.ps1 -Yes     # sends them, once, only while Harvesta's DB2 is stalled
#   .\tools\db2\db2-getcur.ps1 -Yes -Pitch
#
# Rules it holds to:
#  - Rule 8: one request at a time, each on a worker thread with a 500 ms guard. If one has not
#    returned: stop, report, and pull the DB2's USB cable. No retry and no port cycle: the driver's
#    call cannot be cancelled while it holds its lock.
#  - Never while the port cycle may run (Harvesta's default from v0.4.2): it refuses unless the
#    running Harvesta was started with HARVESTA_DB2_PORT_CYCLE=0 (its run.json from
#    tools\laptop-run.ps1), and if db2-portcycle.ps1 is running.
#  - Never during a set: it refuses unless Harvesta's newest health log says the DB2's stream is
#    silent now (a stream_gap or device_stalled in the last 60 s, with no device_reopened since).
#  - The stock driver stopped and restarted the audio pipes around the db2-fwver read at the stall
#    of 6 Nov 16:39, so expect the same here (it did not bring the stream back then).
#  - With v0.4.1 Harvesta resets the DB2 1 s into a stall. For this to run before the reset, the
#    soak needs HARVESTA_RIDE_OUT_MS=5000, and the probe must be started by the stall watch (not yet
#    wired into tools\usbtrace.ps1).
param([switch]$Yes, [switch]$Pitch)
$ErrorActionPreference = 'Stop'

# The app's health logs: %APPDATA%\Harvesta\logs, or, until the app has moved its data folder
# there (HV-045), the folder of v0.4.7 and earlier (as app/src/datafolder.rs chooses). Looked up
# each time, as the move can happen while this runs.
function Get-HarvestaLogs {
    $new = Join-Path $env:APPDATA 'Harvesta'
    $old = Join-Path $env:APPDATA 'BakeryDJ'
    $moving = Test-Path (Join-Path $new '.move-in-progress')
    if ((Test-Path $old) -and ($moving -or -not (Test-Path $new))) { return (Join-Path $old 'logs') }
    return (Join-Path $new 'logs')
}
$path = '\\?\USB#VID_0A4A&PID_FFD2#no_serial_number#{02b63b79-8974-4752-9f02-9cd7d07df581}\CONTROL'
$requests = @(
    @{ Name = "vendor 'V' read (15 bytes, raw)"; Rt = 0xC0; Rq = 0x56; Value = 0; Index = 0; Len = 15 },
    @{ Name = 'GET_CUR sampling frequency, EP 0x86 (PCM IN)'; Rt = 0xA2; Rq = 0x81; Value = 0x0100; Index = 0x0086; Len = 3 },
    @{ Name = 'GET_CUR sampling frequency, EP 0x05 (PCM OUT)'; Rt = 0xA2; Rq = 0x81; Value = 0x0100; Index = 0x0005; Len = 3 },
    @{ Name = 'GET_CUR sampling frequency, EP 0x00 (as the driver asks)'; Rt = 0xA2; Rq = 0x81; Value = 0x0100; Index = 0x0000; Len = 3 },
    @{ Name = "vendor 'I' read (raw)"; Rt = 0xC0; Rq = 0x49; Value = 0; Index = 0; Len = 1 }
)
if ($Pitch) { $requests += @{ Name = 'GET_CUR pitch, EP 0x86 (a STALL means not supported)'; Rt = 0xA2; Rq = 0x81; Value = 0x0200; Index = 0x0086; Len = 1 } }
foreach ($q in $requests) { "would send: {0} (bmRequestType 0x{1:X2}, bRequest 0x{2:X2}, wValue 0x{3:X4}, wIndex 0x{4:X4}, wLength {5})" -f $q.Name, $q.Rt, $q.Rq, $q.Value, $q.Index, $q.Len }
if (-not $Yes) { 'Nothing sent. Run with -Yes to send them once, at a stall.'; exit }

# never while the port cycle may run (rule 8)
$hv = Get-Process harvesta -ErrorAction SilentlyContinue
$runs = Join-Path $PSScriptRoot '..\..\runs'
foreach ($p in $hv) {
    $cycleOff = $false
    foreach ($pidFile in Get-ChildItem $runs -Recurse -Filter pid.txt -ErrorAction SilentlyContinue) {
        if ((Get-Content $pidFile.FullName -ErrorAction SilentlyContinue | Select-Object -First 1).Trim() -ne "$($p.Id)") { continue }
        $run = Get-Content (Join-Path $pidFile.DirectoryName 'run.json') -Raw -ErrorAction SilentlyContinue | ConvertFrom-Json
        if ($run -and ($run.env -match '^HARVESTA_DB2_PORT_CYCLE=0$')) { $cycleOff = $true }
    }
    if (-not $cycleOff) { throw "Harvesta (pid $($p.Id)) was not started with HARVESTA_DB2_PORT_CYCLE=0: its port cycle may run" }
}
if (Get-CimInstance Win32_Process -Filter "Name like 'powershell%' or Name like 'pwsh%'" | Where-Object { $_.CommandLine -match 'db2-portcycle' }) { throw 'db2-portcycle.ps1 is running' }

# only while the DB2 is stalled now (never during a set)
if (-not $hv) { throw 'Harvesta is not running: nothing says the DB2 is stalled' }
$log = Get-ChildItem (Get-HarvestaLogs) -Filter 'health-*.jsonl' | Sort-Object LastWriteTime | Select-Object -Last 1
$events = Get-Content $log.FullName -Tail 400 | Where-Object { $_ -match '"event"' } | ForEach-Object { $_ | ConvertFrom-Json }
$silent = $events | Where-Object { $_.event -in 'stream_gap', 'device_stalled' } | Select-Object -Last 1
$back = $events | Where-Object { $_.event -eq 'device_reopened' } | Select-Object -Last 1
if (-not $silent -or ([datetime]$silent.t) -lt (Get-Date).AddSeconds(-60) -or ($back -and ([datetime]$back.t) -ge ([datetime]$silent.t))) { throw "the DB2 is not stalled now (newest health log $($log.Name)): not during a set" }
"stalled: $($silent.t) $($silent.event)"

Add-Type @"
using System; using System.Runtime.InteropServices; using System.Threading.Tasks; using Microsoft.Win32.SafeHandles;
public static class G {
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)]
  public static extern SafeFileHandle CreateFile(string n, uint a, uint s, IntPtr sa, uint d, uint f, IntPtr t);
  [DllImport("kernel32.dll", SetLastError=true)]
  static extern bool DeviceIoControl(SafeFileHandle h, uint c, byte[] i, int il, byte[] o, int ol, out int r, IntPtr ov);
  // one control request through IOCTL 0x220008 (8-byte setup + data), on a worker thread
  public static Task<string> Send(SafeFileHandle h, byte[] b) {
    return Task.Run(() => {
      int r; bool ok = DeviceIoControl(h, 0x220008, b, b.Length, b, b.Length, out r, IntPtr.Zero);
      if (!ok) return "FAILED err " + Marshal.GetLastWin32Error();
      int n = Math.Max(0, r - 8); var s = new string[n];
      for (int k = 0; k < n; k++) s[k] = b[8 + k].ToString("x2");
      return string.Join(" ", s);
    });
  }
}
"@
$h = [G]::CreateFile($path, [uint32]3221225472, [uint32]3, [IntPtr]::Zero, [uint32]3, [uint32]0, [IntPtr]::Zero)
if ($h.IsInvalid) { throw "open failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
"start: $(Get-Date -Format o)"
$sw = [Diagnostics.Stopwatch]::StartNew()
foreach ($q in $requests) {
    $b = New-Object byte[] (8 + $q.Len)
    $b[0] = $q.Rt; $b[1] = $q.Rq
    [BitConverter]::GetBytes([uint16]$q.Value).CopyTo($b, 2); [BitConverter]::GetBytes([uint16]$q.Index).CopyTo($b, 4); [BitConverter]::GetBytes([uint16]$q.Len).CopyTo($b, 6)
    $t0 = $sw.Elapsed.TotalMilliseconds
    $task = [G]::Send($h, $b)
    if (-not $task.Wait(500)) {
        "{0}: no answer within 500 ms (sent at {1:N0} ms)." -f $q.Name, $t0
        'STOP. Report this. Pull the DB2''s USB cable. Do not retry and do not cycle the port: the request is still inside the driver, under its lock, and cannot be cancelled.' 
        # the handle is left open on purpose: closing it under a pending request is not safe
        exit 2
    }
    "{0}: {1}  ({2:N1} ms, at {3:N0} ms)" -f $q.Name, $task.Result, ($sw.Elapsed.TotalMilliseconds - $t0), $t0
}
$h.Close()
"end: $(Get-Date -Format o)"

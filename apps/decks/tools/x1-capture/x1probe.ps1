<#
  x1probe: talk to the Kontrol X1 MK1 units through Native Instruments' own driver (the way
  Traktor does, HV-008 route 3), with Traktor closed. No driver is changed.

    x1probe.ps1 list                 the units NI's driver offers, with their serial numbers
    x1probe.ps1 read  [-Seconds 20]  print the 24-byte control reports as they come
    x1probe.ps1 leds  [-Level 127]   light every LED, then each in turn, then back to dim
    x1probe.ps1 ioctl -Code 0x... [-In hex] [-OutLen n]   one raw call (for working out buffers)

  Facts used (reference/parity/x1mk1-traktor-trace.md and the 5 Nov capture):
  interface {612601DB-4776-4127-BAB5-D84B8644E530}; IOCTLs of type 0x8089: 0x80892004 USB
  descriptor query (in: an 8-byte setup packet), 0x80892018 command (byte 0 = command; 0x0C +
  31 LED values), 0x8089200C / 0x80892044 read input, 0x80892008 start (value 10).
#>
param(
    [Parameter(Position = 0)][ValidateSet('list', 'read', 'leds', 'ioctl')][string]$Action = 'list',
    [int]$Seconds = 20,
    [int]$Level = 127,
    [string]$Unit = '',
    [string]$Code = '',
    [string]$In = '',
    [int]$OutLen = 1024
)
$ErrorActionPreference = 'Stop'
# Windows PowerShell reads 0x8089.... as a negative Int32: the codes as UInt32
function Code([string]$hex) { [Convert]::ToUInt32($hex, 16) }
$IoDesc = Code '80892004'; $IoCmd = Code '80892018'; $IoRead1 = Code '80892044'; $IoRead = Code '8089200C'

Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class NiX1 {
    [StructLayout(LayoutKind.Sequential)]
    struct SP_DEVICE_INTERFACE_DATA { public int cbSize; public Guid InterfaceClassGuid; public int Flags; public IntPtr Reserved; }

    [DllImport("setupapi.dll", SetLastError = true)]
    static extern IntPtr SetupDiGetClassDevsW(ref Guid g, IntPtr e, IntPtr h, int flags);
    [DllImport("setupapi.dll", SetLastError = true)]
    static extern bool SetupDiEnumDeviceInterfaces(IntPtr set, IntPtr info, ref Guid g, int idx, ref SP_DEVICE_INTERFACE_DATA d);
    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool SetupDiGetDeviceInterfaceDetailW(IntPtr set, ref SP_DEVICE_INTERFACE_DATA d, IntPtr detail, int size, out int need, IntPtr info);
    [DllImport("setupapi.dll")]
    static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    public static extern IntPtr CreateFileW(string name, uint access, uint share, IntPtr sa, uint disp, uint flags, IntPtr t);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool DeviceIoControl(IntPtr h, uint code, IntPtr inBuf, int inLen, IntPtr outBuf, int outLen, IntPtr ret, IntPtr ov);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool GetOverlappedResult(IntPtr h, IntPtr ov, out int n, bool wait);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern IntPtr CreateEventW(IntPtr sa, bool manual, bool initial, IntPtr name);
    [DllImport("kernel32.dll")]
    static extern uint WaitForSingleObject(IntPtr h, uint ms);
    [DllImport("kernel32.dll")]
    static extern bool CancelIo(IntPtr h);
    [DllImport("kernel32.dll")]
    public static extern bool CloseHandle(IntPtr h);

    public static Guid Iface = new Guid("612601DB-4776-4127-BAB5-D84B8644E530");

    public static List<string> Paths() {
        var list = new List<string>();
        Guid g = Iface;
        IntPtr set = SetupDiGetClassDevsW(ref g, IntPtr.Zero, IntPtr.Zero, 0x12);
        if (set == new IntPtr(-1)) return list;
        for (int i = 0; ; i++) {
            var d = new SP_DEVICE_INTERFACE_DATA(); d.cbSize = Marshal.SizeOf(d);
            if (!SetupDiEnumDeviceInterfaces(set, IntPtr.Zero, ref g, i, ref d)) break;
            int need;
            SetupDiGetDeviceInterfaceDetailW(set, ref d, IntPtr.Zero, 0, out need, IntPtr.Zero);
            IntPtr buf = Marshal.AllocHGlobal(need);
            Marshal.WriteInt32(buf, IntPtr.Size == 8 ? 8 : 6);
            if (SetupDiGetDeviceInterfaceDetailW(set, ref d, buf, need, out need, IntPtr.Zero))
                list.Add(Marshal.PtrToStringUni(buf + 4));
            Marshal.FreeHGlobal(buf);
        }
        SetupDiDestroyDeviceInfoList(set);
        return list;
    }

    public static IntPtr Open(string path) {
        // GENERIC_READ|GENERIC_WRITE, share read|write, OPEN_EXISTING, FILE_FLAG_OVERLAPPED (as Traktor)
        return CreateFileW(path, 0xC0000000, 3, IntPtr.Zero, 3, 0x40000000, IntPtr.Zero);
    }

    /// One overlapped DeviceIoControl with a timeout. Returns the output bytes, or null on
    /// timeout (cancelled). Throws on an error, with the Win32 code.
    public static byte[] Ioctl(IntPtr h, uint code, byte[] input, int outLen, uint timeoutMs) {
        int ovSize = IntPtr.Size == 8 ? 32 : 20;
        IntPtr ov = Marshal.AllocHGlobal(ovSize);
        for (int i = 0; i < ovSize; i++) Marshal.WriteByte(ov, i, 0);
        IntPtr ev = CreateEventW(IntPtr.Zero, true, false, IntPtr.Zero);
        Marshal.WriteIntPtr(ov, ovSize - IntPtr.Size, ev);
        IntPtr inBuf = IntPtr.Zero, outBuf = IntPtr.Zero;
        try {
            int inLen = input == null ? 0 : input.Length;
            if (inLen > 0) { inBuf = Marshal.AllocHGlobal(inLen); Marshal.Copy(input, 0, inBuf, inLen); }
            if (outLen > 0) outBuf = Marshal.AllocHGlobal(outLen);
            bool ok = DeviceIoControl(h, code, inBuf, inLen, outBuf, outLen, IntPtr.Zero, ov);
            int err = Marshal.GetLastWin32Error();
            if (!ok && err != 997) throw new Exception("DeviceIoControl 0x" + code.ToString("X8") + " failed, error " + err);
            if (WaitForSingleObject(ev, timeoutMs) != 0) {
                CancelIo(h);
                int dummy; GetOverlappedResult(h, ov, out dummy, true);
                return null;
            }
            int n;
            if (!GetOverlappedResult(h, ov, out n, false)) throw new Exception("0x" + code.ToString("X8") + " completed with error " + Marshal.GetLastWin32Error());
            var res = new byte[n];
            if (n > 0) Marshal.Copy(outBuf, res, 0, n);
            return res;
        } finally {
            if (inBuf != IntPtr.Zero) Marshal.FreeHGlobal(inBuf);
            if (outBuf != IntPtr.Zero) Marshal.FreeHGlobal(outBuf);
            CloseHandle(ev);
            Marshal.FreeHGlobal(ov);
        }
    }

    public static string Hex(byte[] b) { return b == null ? "(timeout)" : BitConverter.ToString(b).Replace("-", " "); }
}
"@

function Units {
    $paths = [NiX1]::Paths()
    if (-not $paths.Count) { throw "NI's driver offers no X1 MK1 (interface {612601DB-...}). Is Traktor holding them, or are they unplugged?" }
    foreach ($p in $paths) {
        $h = [NiX1]::Open($p)
        if ($h -eq [IntPtr]-1) { [pscustomobject]@{ Path = $p; Handle = $null; Serial = '?'; Error = [Runtime.InteropServices.Marshal]::GetLastWin32Error() }; continue }
        $serial = if ($p -match '#sn-([0-9a-z]+)_*#') { $Matches[1].ToUpper() } else { '?' }
        $descText = ''
        if ($Action -eq 'list') { try {
            # device descriptor: GET_DESCRIPTOR(DEVICE), 18 bytes
            $dd = [NiX1]::Ioctl($h, $IoDesc, [byte[]](0x80, 6, 0, 1, 0, 0, 18, 0), 18, 500)
            $iSerial = if ($dd -and $dd.Length -ge 17) { $dd[16] } else { 5 }
            $sd = [NiX1]::Ioctl($h, $IoDesc, [byte[]](0x80, 6, $iSerial, 3, 9, 4, 2, 1), 258, 500)
            $descText = [NiX1]::Hex($dd) + ' / serial string: ' + [NiX1]::Hex($sd)
        } catch { $descText = "descriptor query failed: $($_.Exception.Message)" } }
        [pscustomobject]@{ Path = $p; Handle = $h; Serial = $serial; Descriptor = $descText }
    }
}

function Pick($units) {
    if ($Unit) { $units | Where-Object { $_.Serial -like "*$Unit*" } } else { $units }
}

switch ($Action) {
    'list' {
        foreach ($u in Units) {
            "unit: serial [$($u.Serial)]"
            "  path: $($u.Path)"
            if ($u.Handle) { "  device descriptor: $($u.Descriptor)"; [void][NiX1]::CloseHandle($u.Handle) } else { "  could not open: error $($u.Error)" }
        }
    }
    'read' {
        $units = @(Pick (Units) | Where-Object Handle)
        # Traktor's start, on the handle that then reads: 0x80892008 with 10, then the X1 command
        # 0B FF 02 05 (reference/parity/x1mk1-traktor-trace.md)
        foreach ($u in $units) {
            [void][NiX1]::Ioctl($u.Handle, (Code '80892008'), [byte[]](10, 0, 0, 0), 0, 500)
            [void][NiX1]::Ioctl($u.Handle, $IoCmd, [byte[]](0x0B, 0xFF, 2, 5), 64, 500)
        }
        "reading $Seconds s from: " + (($units | ForEach-Object { $_.Serial }) -join ', ') + "  (press some buttons, turn a knob)"
        $end = (Get-Date).AddSeconds($Seconds)
        $last = @{}
        $first = $true
        while ((Get-Date) -lt $end) {
            foreach ($u in $units) {
                $code = if ($first) { $IoRead1 } else { $IoRead }
                try { $b = [NiX1]::Ioctl($u.Handle, $code, $null, 1024, 500) } catch { "  [$($u.Serial)] $($_.Exception.Message)"; $b = $null }
                if ($b) {
                    $hex = [NiX1]::Hex($b)
                    if ($last[$u.Serial] -ne $hex) { "{0} [{1}] {2} bytes: {3}" -f (Get-Date -Format 'HH:mm:ss.fff'), $u.Serial, $b.Length, $hex; $last[$u.Serial] = $hex }
                }
            }
            $first = $false
        }
        $units | ForEach-Object { [void][NiX1]::CloseHandle($_.Handle) }
    }
    'leds' {
        $units = @(Pick (Units) | Where-Object Handle)
        foreach ($u in $units) {
            "[$($u.Serial)] all LEDs at $Level"
            $frame = [byte[]](@(0x0C) + @(,[byte]$Level) * 31)
            "  reply: " + [NiX1]::Hex([NiX1]::Ioctl($u.Handle, $IoCmd, $frame, 512, 500))
            Start-Sleep -Milliseconds 1500
            for ($i = 0; $i -lt 31; $i++) {
                $f = [byte[]](@(0x0C) + @(,[byte]5) * 31); $f[1 + $i] = [byte]$Level
                [void][NiX1]::Ioctl($u.Handle, $IoCmd, $f, 512, 500)
                Start-Sleep -Milliseconds 250
            }
            [void][NiX1]::Ioctl($u.Handle, $IoCmd, [byte[]](@(0x0C) + @(,[byte]5) * 31), 512, 500)
            "  done, back to dim"
            [void][NiX1]::CloseHandle($u.Handle)
        }
    }
    'ioctl' {
        $units = @(Pick (Units) | Where-Object Handle)
        $bytes = if ($In) { [byte[]]($In -split '[ ,]+' | Where-Object { $_ } | ForEach-Object { [Convert]::ToByte($_, 16) }) } else { $null }
        foreach ($u in $units) {
            try { "[$($u.Serial)] " + [NiX1]::Hex([NiX1]::Ioctl($u.Handle, (Code ($Code -replace '^0x', '')), $bytes, $OutLen, 1000)) } catch { "[$($u.Serial)] $($_.Exception.Message)" }
            [void][NiX1]::CloseHandle($u.Handle)
        }
    }
}

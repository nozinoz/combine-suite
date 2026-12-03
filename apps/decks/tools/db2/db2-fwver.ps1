# Read the DB2's Ploytec audio-firmware version through the installed driver, exactly as
# FWUpdater_XONE_DB2 does at start-up: IOCTL 0x220008 on the "\CONTROL" interface carries a raw
# USB control request (8-byte setup header + data). Read-only: 'V' (0x56) and 'I' (0x49) IN requests.
$path = '\\?\USB#VID_0A4A&PID_FFD2#no_serial_number#{02b63b79-8974-4752-9f02-9cd7d07df581}\CONTROL'
Add-Type @"
using System; using System.Runtime.InteropServices; using Microsoft.Win32.SafeHandles;
public static class P {
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)]
  public static extern SafeFileHandle CreateFile(string n, uint a, uint s, IntPtr sa, uint d, uint f, IntPtr t);
  [DllImport("kernel32.dll", SetLastError=true)]
  public static extern bool DeviceIoControl(SafeFileHandle h, uint c, byte[] i, int il, byte[] o, int ol, out int r, IntPtr ov);
}
"@
$h = [P]::CreateFile($path, [uint32]3221225472, [uint32]3, [IntPtr]::Zero, [uint32]3, [uint32]0, [IntPtr]::Zero)
if ($h.IsInvalid) { throw "open failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
function Vendor-In([byte]$bmReq, [byte]$bReq, [uint16]$wValue, [uint16]$wIndex, [uint16]$len) {
  $b = New-Object byte[] (8 + $len)
  $b[0] = $bmReq; $b[1] = $bReq
  [BitConverter]::GetBytes($wValue).CopyTo($b, 2); [BitConverter]::GetBytes($wIndex).CopyTo($b, 4); [BitConverter]::GetBytes($len).CopyTo($b, 6)
  $r = 0
  $ok = [P]::DeviceIoControl($h, 0x220008, $b, $b.Length, $b, $b.Length, [ref]$r, [IntPtr]::Zero)
  if (-not $ok) { return "FAILED err $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
  $n = [Math]::Max(0, $r - 8)
  return ($b[8..(8 + $n - 1)] | ForEach-Object { $_.ToString('x2') }) -join ' '
}
function Ioctl-Out([uint32]$code, [int]$len) {
  $o = New-Object byte[] $len; $r = 0
  $ok = [P]::DeviceIoControl($h, $code, $null, 0, $o, $len, [ref]$r, [IntPtr]::Zero)
  if (-not $ok) { return "FAILED err $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
  return ($o[0..($r - 1)] | ForEach-Object { $_.ToString('x2') }) -join ' '
}
$v = Vendor-In 0xC0 0x56 0 0 8
"V (0xC0/0x56, 8 bytes): $v"
if ($v -notmatch 'FAILED') {
  $bytes = $v -split ' ' | ForEach-Object { [Convert]::ToByte($_, 16) }
  "  => audio firmware {0}.{1}.{2} (k{3})  [FWUpdater formula: b1.(b2/10).(b2%10), chip id b0]" -f $bytes[1], [int][Math]::Floor($bytes[2] / 10), ($bytes[2] % 10), [char]$bytes[0]
}
"I (0xC0/0x49, 1 byte): $(Vendor-In 0xC0 0x49 0 0 1)"
"ioctl 0x220000 (64 B): $(Ioctl-Out 0x220000 64)"
"ioctl 0x220004 (64 B): $(Ioctl-Out 0x220004 64)"
"ioctl 0x22009c (4 B):  $(Ioctl-Out 0x22009c 4)"
"ioctl 0x2200a4 (4 B):  $(Ioctl-Out 0x2200a4 4)"
"ioctl 0x220098 (16 B): $(Ioctl-Out 0x220098 16)"
$h.Close()

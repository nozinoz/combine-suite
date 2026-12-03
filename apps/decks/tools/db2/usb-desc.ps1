# Read a USB device's descriptors and current pipes through its parent hub (what USBView does).
# Needs no driver change. Usage: usb-desc.ps1 -Hub "<hub symbolic name>" -Port 9
param([string]$Hub = '\\?\USB#ROOT_HUB30#4&29c6d19a&0&0#{f18a0e88-c30c-11d0-8815-00a0c906bed8}', [int]$Port = 9)
Add-Type @"
using System; using System.Runtime.InteropServices; using Microsoft.Win32.SafeHandles;
public static class U {
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)]
  public static extern SafeFileHandle CreateFile(string n, uint a, uint s, IntPtr sa, uint d, uint f, IntPtr t);
  [DllImport("kernel32.dll", SetLastError=true)]
  public static extern bool DeviceIoControl(SafeFileHandle h, uint c, byte[] i, int il, byte[] o, int ol, out int r, IntPtr ov);
}
"@
$h = [U]::CreateFile($Hub, [uint32]3221225472, [uint32]3, [IntPtr]::Zero, [uint32]3, [uint32]0, [IntPtr]::Zero)
if ($h.IsInvalid) { throw "open hub failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }

# IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX
$buf = New-Object byte[] 4096; [BitConverter]::GetBytes([uint32]$Port).CopyTo($buf, 0)
$ret = 0
if (-not [U]::DeviceIoControl($h, 0x220448, $buf, $buf.Length, $buf, $buf.Length, [ref]$ret, [IntPtr]::Zero)) { throw "conn info failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
$dd = $buf[4..21]
"device descriptor: bcdUSB {0:x4} class {1:x2} maxp0 {2} VID {3:x4} PID {4:x4} bcdDevice {5:x4} iMfr {6} iProd {7} iSer {8} nCfg {9}" -f ([BitConverter]::ToUInt16($dd,2)),$dd[4],$dd[7],([BitConverter]::ToUInt16($dd,8)),([BitConverter]::ToUInt16($dd,10)),([BitConverter]::ToUInt16($dd,12)),$dd[14],$dd[15],$dd[16],$dd[17]
$speedNames = @('low','full','high','super')
"current config {0}  speed {1}  isHub {2}  address {3}  openPipes {4}  status {5}" -f $buf[22], $speedNames[$buf[23]], $buf[24], ([BitConverter]::ToUInt16($buf,25)), ([BitConverter]::ToUInt32($buf,27)), ([BitConverter]::ToUInt32($buf,31))
$n = [BitConverter]::ToUInt32($buf,27); $off = 35
$types = @('control','isoc','bulk','interrupt')
for ($i = 0; $i -lt $n; $i++) {
  $e = $buf[($off + $i*11)..($off + $i*11 + 10)]
  $w = [BitConverter]::ToUInt16($e,4); $mp = $w -band 0x7ff; $mult = (($w -shr 11) -band 3) + 1; $ty = $types[$e[3] -band 3]
  "  open pipe: EP 0x{0:x2} {1,-9} wMaxPacketSize {2} x{3} bInterval {4}" -f $e[2], $ty, $mp, $mult, $e[6]
}

# IOCTL_USB_GET_DESCRIPTOR_FROM_NODE_CONNECTION: full configuration descriptor
function Get-Desc([uint16]$wValue, [uint16]$wIndex, [uint16]$len) {
  $b = New-Object byte[] (12 + $len)
  [BitConverter]::GetBytes([uint32]$Port).CopyTo($b,0); $b[4]=0x80; $b[5]=6
  [BitConverter]::GetBytes($wValue).CopyTo($b,6); [BitConverter]::GetBytes($wIndex).CopyTo($b,8); [BitConverter]::GetBytes($len).CopyTo($b,10)
  $r = 0
  if (-not [U]::DeviceIoControl($h, 0x220410, $b, $b.Length, $b, $b.Length, [ref]$r, [IntPtr]::Zero)) { return $null }
  return $b[12..($r-1)]
}
$c = Get-Desc 0x0200 0 9
$total = [BitConverter]::ToUInt16($c,2)
$c = Get-Desc 0x0200 0 $total
"configuration descriptor: {0} bytes, {1} interfaces, bConfigurationValue {2}, attributes 0x{3:x2}, maxPower {4} mA" -f $total, $c[4], $c[5], $c[7], ($c[8]*2)
$p = 0
while ($p -lt $c.Length) {
  $l = $c[$p]; $t = $c[$p+1]
  switch ($t) {
    4 { "  interface {0} alt {1}: {2} endpoints, class {3:x2}/{4:x2}/{5:x2}" -f $c[$p+2],$c[$p+3],$c[$p+4],$c[$p+5],$c[$p+6],$c[$p+7] }
    5 { $w = [BitConverter]::ToUInt16($c,$p+4); $mp = $w -band 0x7ff; $mult = (($w -shr 11) -band 3) + 1; $ty = $types[$c[$p+3] -band 3]
        "    EP 0x{0:x2} {1,-9} wMaxPacketSize {2} x{3} bInterval {4}" -f $c[$p+2], $ty, $mp, $mult, $c[$p+6] }
    default { "  descriptor type 0x{0:x2} len {1}: {2}" -f $t, $l, (($c[$p..($p+$l-1)] | ForEach-Object { $_.ToString('x2') }) -join ' ') }
  }
  if ($l -eq 0) { break }; $p += $l
}
foreach ($idx in 1..3) {
  $s = Get-Desc (0x0300 + $idx) 0x0409 255
  if ($s) { "string {0}: {1}" -f $idx, [Text.Encoding]::Unicode.GetString($s[2..($s[0]-1)]) }
}
$h.Close()

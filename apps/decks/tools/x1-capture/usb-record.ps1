<#
  Records both USBPcap root hubs (all devices, packets cut to 128 bytes so the Xone:DB2's audio
  does not fill the disk) until C:\Users\Public\stop-usb-record exists. Run as administrator
  (Claude runs it over SSH). Files: runs\captures\<name>-usbpcapN.pcap
#>
param([string]$Name = ('x1-guided-' + (Get-Date -Format 'yyyyMMdd-HHmm')), [int]$SnapLen = 128)
$repo = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$dir = Join-Path $repo 'runs\captures'
New-Item -ItemType Directory -Force $dir | Out-Null
$stop = 'C:\Users\Public\stop-usb-record'
Remove-Item $stop -ErrorAction SilentlyContinue
$cmd = 'C:\Program Files\USBPcap\USBPcapCMD.exe'
$procs = foreach ($n in 1, 2) {
    $file = Join-Path $dir "$Name-usbpcap$n.pcap"
    Start-Process $cmd -ArgumentList "-d \\.\USBPcap$n -o `"$file`" -A -s $SnapLen --inject-descriptors" -PassThru -WindowStyle Hidden
}
"recording: " + (($procs | ForEach-Object { $_.Id }) -join ', ')
while (-not (Test-Path $stop)) { Start-Sleep -Milliseconds 500 }
Start-Sleep 2
# these are the capture processes this script started
$procs | ForEach-Object { Stop-Process -Id $_.Id -ErrorAction SilentlyContinue }
Remove-Item $stop -ErrorAction SilentlyContinue
Get-ChildItem $dir -Filter "$Name-*" | ForEach-Object { "{0} {1:N0} bytes" -f $_.Name, $_.Length }

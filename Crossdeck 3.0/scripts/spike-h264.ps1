[CmdletBinding()]
param([ValidateRange(1,180)][int]$Seconds = 30)
$ErrorActionPreference = 'Stop'
$adb = Join-Path $env:LOCALAPPDATA 'Android/Sdk/platform-tools/adb.exe'
$ffplay = (Get-Command ffplay -ErrorAction Stop).Source
if (-not (Test-Path $adb)) { throw 'adb missing; run bootstrap first' }
# shortcut: adb shell capture bypasses the app permission flow, replace with MediaProjection before M6.
$capture = [Diagnostics.Process]::new()
$capture.StartInfo = [Diagnostics.ProcessStartInfo]::new($adb)
$capture.StartInfo.UseShellExecute = $false
$capture.StartInfo.CreateNoWindow = $true
$capture.StartInfo.RedirectStandardOutput = $true
foreach ($arg in @('exec-out','screenrecord','--output-format=h264','--bframes','0','--bit-rate','12000000','--size','1080x1920','--time-limit',"$Seconds",'-')) { $capture.StartInfo.ArgumentList.Add($arg) }
$viewer = [Diagnostics.Process]::new()
$viewer.StartInfo = [Diagnostics.ProcessStartInfo]::new($ffplay)
$viewer.StartInfo.UseShellExecute = $false
$viewer.StartInfo.CreateNoWindow = $true
$viewer.StartInfo.RedirectStandardInput = $true
foreach ($arg in @('-hide_banner','-nostats','-loglevel','info','-flags','low_delay','-framedrop','-probesize','32','-analyzeduration','0','-f','h264','-i','pipe:0','-window_title','CrossDeck M0 H264 spike','-x','432','-y','768','-autoexit')) { $viewer.StartInfo.ArgumentList.Add($arg) }
try {
    if (-not $viewer.Start() -or -not $capture.Start()) { throw 'Unable to start media spike' }
    $copy = $capture.StandardOutput.BaseStream.CopyToAsync($viewer.StandardInput.BaseStream)
    if (-not $capture.WaitForExit(($Seconds + 15) * 1000)) { throw 'Capture exceeded deadline' }
    $null = $copy.GetAwaiter().GetResult()
    $viewer.StandardInput.Close()
    if ($capture.ExitCode -ne 0) { throw "Android capture failed: $($capture.ExitCode)" }
    if (-not $viewer.WaitForExit(15000)) { throw 'Viewer did not terminate' }
    if ($viewer.ExitCode -ne 0) { throw "Decode failed: $($viewer.ExitCode)" }
    Write-Host 'H.264 capture/decode completed. Glass-to-glass latency requires external camera measurement.'
} finally {
    foreach ($process in @($capture, $viewer)) {
        if ($process.Id -and -not $process.HasExited) { $process.Kill($true) }
        $process.Dispose()
    }
}

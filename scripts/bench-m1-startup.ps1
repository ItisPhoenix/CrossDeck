[CmdletBinding()]
param([ValidateRange(1,100)][int]$Samples=20)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot
$brand=Get-Content (Join-Path $root 'brand.json') -Raw|ConvertFrom-Json
$exe=Join-Path $root 'apps/windows/src-tauri/target/release/crossdeck-windows.exe'
$journal=Join-Path (Join-Path $env:LOCALAPPDATA $brand.windowsId) 'session-events.jsonl'
if(-not (Test-Path $exe)){throw 'Build the Windows app first'}
$results=[Collections.Generic.List[object]]::new()
for($trial=1;$trial -le $Samples;$trial++) {
    Get-Process crossdeck-windows -ErrorAction SilentlyContinue|Where-Object {$_.Path -eq $exe}|Stop-Process
    $launch=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $process=Start-Process -FilePath $exe -ArgumentList '--background' -WindowStyle Hidden -PassThru
    $deadline=[Diagnostics.Stopwatch]::StartNew()
    $connected=$null
    while($deadline.ElapsedMilliseconds -lt 10000) {
        if(Test-Path $journal) {
            foreach($line in Get-Content $journal -Tail 40) {
                try{$event=$line|ConvertFrom-Json}catch{continue}
                if($event.process_id -eq $process.Id -and $event.timestamp_ms -ge $launch -and $event.event -eq 'connected'){$connected=$event;break}
            }
        }
        if($null -ne $connected){break}
        if($process.HasExited){throw "Trial $trial exited before connecting"}
        Start-Sleep -Milliseconds 40
    }
    if($null -eq $connected){throw "Trial $trial did not reconnect without input within 10 seconds"}
    $sample=[pscustomobject]@{trial=$trial;launch_to_connected_ms=([long]$connected.timestamp_ms-$launch);core_to_connected_ms=[long]$connected.elapsed_ms;app_taps=0}
    $results.Add($sample)
    Write-Host "Trial $trial : launch $($sample.launch_to_connected_ms) ms; core $($sample.core_to_connected_ms) ms; zero taps"
}
if($results.Count -ne $Samples){throw 'Missing startup samples'}
$ordered=@($results.launch_to_connected_ms|Sort-Object)
$p95=$ordered[[math]::Ceiling($Samples*0.95)-1]
$report=[ordered]@{scenario='real Windows app process restart; phone remains running';samples=$Samples;reference='Start-Process invocation to authenticated connected journal event';p95_ms=$p95;max_ms=$ordered[-1];target_ms=2000;passed=($p95 -lt 2000);results=@($results.ToArray())}
$output=Join-Path $root 'artifacts/m1-pc-process-restart.json'
$report|ConvertTo-Json -Depth 8|Set-Content $output
Write-Host "p95 $p95 ms; result saved to $output"
if($p95 -ge 2000){throw 'Startup reconnect p95 target failed'}

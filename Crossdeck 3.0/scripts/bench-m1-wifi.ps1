[CmdletBinding()]
param([string]$Serial,[ValidateRange(1,50)][int]$Samples=20,[switch]$SelfTest)
$ErrorActionPreference='Stop'
function Network-Reference($Events,[long]$Enabled,[long]$Connected) {
    $before=$Events|Where-Object {$_.event -eq 'network_available' -and $_.timestamp_ms -ge $Enabled -and $_.timestamp_ms -le $Connected}|Select-Object -Last 1
    if($null -ne $before){return $before}
    $Events|Where-Object {$_.event -eq 'network_available' -and $_.timestamp_ms -gt $Connected -and $_.timestamp_ms -le ($Connected+1000)}|Select-Object -First 1
}
if($SelfTest){
    $events=@([pscustomobject]@{event='network_available';timestamp_ms=90},[pscustomobject]@{event='network_available';timestamp_ms=210})
    if((Network-Reference $events 100 200).timestamp_ms -ne 210){throw 'Late callback test failed'}
    if((Network-Reference $events 80 200).timestamp_ms -ne 90){throw 'Earlier callback test failed'}
    if($null -ne (Network-Reference @() 100 200)){throw 'Missing callback test failed'}
    'Three timing-reference checks passed';return
}
if([string]::IsNullOrWhiteSpace($Serial)){throw 'Specify the USB device serial'}
$root=Split-Path $PSScriptRoot
$adb=Join-Path $env:LOCALAPPDATA 'Android/Sdk/platform-tools/adb.exe'
$brand=Get-Content (Join-Path $root 'brand.json') -Raw|ConvertFrom-Json
if($brand.androidId -notmatch '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$'){throw 'Invalid Android package id'}
$helper=Join-Path $root 'artifacts/m1-wifi-cycle.sh'
$script="#!/system/bin/sh`nsleep 1`nsvc wifi disable`nsleep 3`ndate +%s%N > /data/local/tmp/crossdeck-m1-wifi-enabled.time`nsvc wifi enable`n"
[IO.File]::WriteAllText($helper,$script)
& $adb -s $Serial push $helper /data/local/tmp/crossdeck-m1-wifi-cycle.sh
if($LASTEXITCODE){throw 'Could not install bounded WiFi test helper'}
function Phone-Milliseconds {
    $value=(& $adb -s $Serial shell date +%s%N).Trim()
    if($LASTEXITCODE -or $value -notmatch '^\d{19}$'){throw 'Phone clock unavailable'}
    [long][math]::Floor([double]$value/1000000)
}
$results=[Collections.Generic.List[object]]::new()
for($trial=1;$trial -le $Samples;$trial++) {
    if(((& $adb -s $Serial shell settings get global wifi_on).Trim()) -ne '1'){throw 'WiFi must be enabled before this test'}
    $started=Phone-Milliseconds
    & $adb -s $Serial shell 'nohup setsid sh /data/local/tmp/crossdeck-m1-wifi-cycle.sh </dev/null >/dev/null 2>&1 &'
    if($LASTEXITCODE){throw 'Could not start self-restoring WiFi cycle'}
    $deadline=[Diagnostics.Stopwatch]::StartNew();$connected=$null;$enabled=$null;$events=@()
    while($deadline.ElapsedMilliseconds -lt 25000) {
        Start-Sleep -Milliseconds 500
        $marker=(& $adb -s $Serial shell cat /data/local/tmp/crossdeck-m1-wifi-enabled.time 2>$null) -join ''
        if($marker -notmatch '^\d{19}$'){continue}
        $enabled=[long][math]::Floor([double]$marker/1000000)
        if($enabled -le $started){continue}
        $lines=& $adb -s $Serial shell run-as $brand.androidId cat files/session-events.jsonl
        if($LASTEXITCODE){throw 'Could not read app-local timing journal'}
        $events=@($lines|ForEach-Object{try{$_|ConvertFrom-Json}catch{}})
        $connected=$events|Where-Object {$_.event -eq 'connected' -and $_.timestamp_ms -ge $enabled}|Select-Object -First 1
        if($null -ne $connected){break}
    }
    if($null -eq $connected){throw "WiFi trial $trial did not reconnect automatically within 25 seconds"}
    $ready=Network-Reference $events $enabled $connected.timestamp_ms
    if($null -eq $ready){Start-Sleep -Milliseconds 250;$lines=& $adb -s $Serial shell run-as $brand.androidId cat files/session-events.jsonl;$events=@($lines|ForEach-Object{try{$_|ConvertFrom-Json}catch{}});$ready=Network-Reference $events $enabled $connected.timestamp_ms}
    $appMs=if($null -ne $ready){[long]$connected.timestamp_ms-[long]$ready.timestamp_ms}else{$null}
    $sample=[pscustomobject]@{trial=$trial;enabled_timestamp_ms=$enabled;connected_timestamp_ms=$connected.timestamp_ms;network_callback_timestamp_ms=$ready.timestamp_ms;wifi_enable_to_connected_ms=([long]$connected.timestamp_ms-$enabled);last_network_callback_to_connected_ms=$appMs;connected_before_callback=($null -ne $appMs -and $appMs -lt 0);app_taps=0}
    $results.Add($sample)
    $sample|ConvertTo-Json -Compress|Add-Content (Join-Path $root 'artifacts/m1-wifi-samples.jsonl')
    Write-Host "Trial $trial : inclusive $($sample.wifi_enable_to_connected_ms) ms; after network callback $appMs ms; zero taps"
}
$app=@($results.last_network_callback_to_connected_ms|Where-Object {$null -ne $_}|Sort-Object)
if($app.Count -ne $Samples){throw 'Missing native network callback timings; cannot claim a p95'}
$inclusive=@($results.wifi_enable_to_connected_ms|Sort-Object)
$rank=[math]::Ceiling($Samples*0.95)-1
$report=[ordered]@{scenario='real Moto WiFi disable for 3 seconds then enable; USB control';samples=$Samples;app_reference='native WiFi/Ethernet IPv4-ready callback relative to authenticated connection; negative means connected before callback delivery';app_p95_ms=$app[$rank];inclusive_p95_ms=$inclusive[$rank];target_ms=2000;app_target_passed=($app[$rank] -lt 2000);inclusive_target_passed=($inclusive[$rank] -lt 2000);results=@($results.ToArray())}
$report|ConvertTo-Json -Depth 8|Set-Content (Join-Path $root 'artifacts/m1-wifi-reconnect.json')
Write-Host "App p95 $($app[$rank]) ms; radio-inclusive p95 $($inclusive[$rank]) ms"
if($app[$rank] -ge 2000){throw 'App reconnect p95 target failed'}

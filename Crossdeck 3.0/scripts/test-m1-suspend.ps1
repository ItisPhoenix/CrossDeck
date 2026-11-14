$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
$root=Split-Path $PSScriptRoot
$before=[ordered]@{scenario='actual Windows S3 suspend/resume';requested_at_utc=[DateTimeOffset]::UtcNow.ToString('O');force=$false;disable_wake_events=$false;user_authorized=$true;result='request pending; verify with native resume journal'}
$before|ConvertTo-Json|Set-Content (Join-Path $root 'artifacts/m1-pc-suspend-test.json')
$result=[System.Windows.Forms.Application]::SetSuspendState([System.Windows.Forms.PowerState]::Suspend,$false,$false)
$before.result=if($result){'suspend API accepted; native journal required to prove wake/reconnect'}else{'suspend API refused'}
$before.returned_at_utc=[DateTimeOffset]::UtcNow.ToString('O')
$before|ConvertTo-Json|Set-Content (Join-Path $root 'artifacts/m1-pc-suspend-test.json')
if(-not $result){throw 'Windows refused the suspend request'}

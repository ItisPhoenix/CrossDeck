[CmdletBinding()]
param([Parameter(Mandatory)][int]$TransportId)
$ErrorActionPreference='Stop'
$adb=Join-Path $env:LOCALAPPDATA 'Android/Sdk/platform-tools/adb.exe'
$root=Split-Path $PSScriptRoot
$brand=Get-Content (Join-Path $root 'brand.json') -Raw|ConvertFrom-Json
$raw=(& $adb -t $TransportId exec-out uiautomator dump /dev/tty) -join "`n"
if($LASTEXITCODE){throw 'Could not read Android UI'}
$match=[regex]::Match($raw,'<\?xml.*</hierarchy>','Singleline')
if(-not $match.Success){throw 'Android UI XML missing'}
[xml]$ui=$match.Value
$owned=@($ui.SelectNodes('//*[@package]')|Where-Object {$_.GetAttribute('package') -eq $brand.androidId})
if(-not $owned.Count){throw 'CrossDeck is not visible; open its activity before this check'}
$bad=@($owned|Where-Object {$_.GetAttribute('text') -eq 'null' -or $_.GetAttribute('content-desc') -eq 'null'})
if($bad.Count){throw 'JSON null leaked into CrossDeck UI'}
'Android UI smoke check passed: app visible, no leaked JSON null'

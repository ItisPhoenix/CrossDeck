[CmdletBinding()]
param([switch]$CheckOnly, [switch]$SelfTest)
$ErrorActionPreference = 'Stop'
function Test-NodeVersion([string]$Version) {
    try { return [version]$Version.TrimStart('v') -ge [version]'24.22.1' } catch { return $false }
}
if ($SelfTest) {
    foreach ($version in @('v18.20.0', 'v24.0.0', 'invalid')) { if (Test-NodeVersion $version) { throw "Accepted unsupported Node $version" } }
    foreach ($version in @('v24.22.1', 'v24.23.0', 'v26.0.0')) { if (-not (Test-NodeVersion $version)) { throw "Rejected supported Node $version" } }
    Write-Host '6 Node version checks passed'; return
}
if (-not $IsWindows -and $PSVersionTable.PSVersion.Major -ge 6) { throw 'Windows is required for this bootstrap.' }
$root = Split-Path $PSScriptRoot
$problems = [Collections.Generic.List[string]]::new()
function Run([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed ($LASTEXITCODE): $($Arguments -join ' ')" }
}
function Need([string]$Label, [bool]$Present, [scriptblock]$Install) {
    if ($Present) { Write-Host "OK: $Label"; return }
    if ($CheckOnly) { $problems.Add("Missing: $Label"); return }
    try { & $Install } catch { $problems.Add("${Label}: $_") }
}
function Winget([string]$Id, [string[]]$Extra = @()) {
    Run winget (@('install', '--id', $Id, '--exact', '--silent', '--accept-package-agreements', '--accept-source-agreements') + $Extra)
}
Need 'Git' ([bool](Get-Command git -ErrorAction SilentlyContinue)) { Winget 'Git.Git' }
$nodeReady = [bool](Get-Command node -ErrorAction SilentlyContinue) -and (Test-NodeVersion (& node --version))
Need 'Node >=24.22.1 (LTS recommended)' $nodeReady { Winget 'OpenJS.NodeJS.LTS' }
Need 'Rustup' ([bool](Get-Command rustup -ErrorAction SilentlyContinue)) { Winget 'Rustlang.Rustup' }
$env:PATH = "$env:USERPROFILE\.cargo\bin;C:\Program Files\nodejs;$env:PATH"
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = if (Test-Path $vswhere) { & $vswhere -all -products '*' -property installationPath }
$compiler = $vs | ForEach-Object { Get-ChildItem "$_\VC\Tools\MSVC\*\bin\Hostx64\x64\cl.exe" -ErrorAction SilentlyContinue }
Need 'MSVC C++ tools' ([bool]$compiler) { Winget 'Microsoft.VisualStudio.2022.BuildTools' @('--override', '--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended') }
$webview = Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe" -ErrorAction SilentlyContinue
Need 'WebView2' ([bool]$webview) { Winget 'Microsoft.EdgeWebView2Runtime' }
$jdk = Get-ChildItem "$env:ProgramFiles\Microsoft\jdk-17*" -Directory -ErrorAction SilentlyContinue | Select-Object -Last 1
Need 'JDK 17' ([bool]$jdk) { Winget 'Microsoft.OpenJDK.17' }
$jdk = Get-ChildItem "$env:ProgramFiles\Microsoft\jdk-17*" -Directory -ErrorAction SilentlyContinue | Select-Object -Last 1
if ($jdk) { $env:JAVA_HOME = $jdk.FullName; $env:PATH = "$env:JAVA_HOME\bin;$env:PATH" }
if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk" }
$sdkmanager = Join-Path $env:ANDROID_HOME 'cmdline-tools\latest\bin\sdkmanager.bat'
Need 'Android command-line tools' (Test-Path $sdkmanager) {
    # Resolve Google's current official archive and verify its published checksum.
    [xml]$repository = (Invoke-WebRequest 'https://dl.google.com/android/repository/repository2-1.xml').Content
    $package = $repository.SelectNodes('//*[local-name()="remotePackage"]') | Where-Object { $_.path -like 'cmdline-tools;*' -and $_.channelRef.ref -eq 'channel-0' } | Sort-Object { [int]$_.revision.major } -Descending | Select-Object -First 1
    $archive = $package.archives.archive | Where-Object { $_.'host-os' -eq 'windows' } | Select-Object -First 1
    if (-not $archive -or $archive.complete.url -notmatch '^commandlinetools-win-[0-9]+_latest.zip$') { throw 'Unexpected Google SDK archive metadata' }
    $staging = Join-Path ([IO.Path]::GetTempPath()) ("crossdeck-sdk-" + [guid]::NewGuid())
    New-Item -ItemType Directory $staging | Out-Null
    $zip = Join-Path $staging 'tools.zip'
    Invoke-WebRequest ("https://dl.google.com/android/repository/" + $archive.complete.url) -OutFile $zip
    $algorithm = if ($archive.complete.checksum.type) { $archive.complete.checksum.type.Replace('-', '').ToUpper() } else { 'SHA1' }
    $checksum = [string]$archive.complete.checksum
    if ((Get-FileHash $zip -Algorithm $algorithm).Hash -ne $checksum) { throw 'Android SDK checksum mismatch' }
    Expand-Archive -LiteralPath $zip -DestinationPath $staging
    New-Item -ItemType Directory -Force (Join-Path $env:ANDROID_HOME 'cmdline-tools') | Out-Null
    Copy-Item -LiteralPath (Join-Path $staging 'cmdline-tools') -Destination (Join-Path $env:ANDROID_HOME 'cmdline-tools\latest') -Recurse
}
if (-not $CheckOnly) {
    Push-Location $root
    try {
        Run rustup @('toolchain', 'install', '1.100.0', '--profile', 'minimal', '--component', 'rustfmt', '--component', 'clippy')
        Run rustup @('target', 'add', '--toolchain', '1.100.0', 'aarch64-linux-android', 'armv7-linux-androideabi', 'x86_64-linux-android')
        if (Test-Path $sdkmanager) {
            # Acceptance is explicitly part of this project's bootstrap specification.
            (1..100 | ForEach-Object { 'y' }) | & $sdkmanager --licenses
            if ($LASTEXITCODE -ne 0) { throw 'Android license acceptance failed' }
            $packages = @{
                'platform-tools' = 'platform-tools/adb.exe'
                'platforms;android-37.0' = 'platforms/android-37.0/android.jar'
                'build-tools;37.0.0' = 'build-tools/37.0.0/aapt2.exe'
                'ndk;27.1.12297006' = 'ndk/27.1.12297006/source.properties'
            }
            $newCli = (Get-Content $sdkmanager -Raw) -match 'Android CLI'
            foreach ($package in $packages.Keys) {
                if (-not (Test-Path (Join-Path $env:ANDROID_HOME $packages[$package]))) {
                    $packagePath = if ($newCli) { $package.Replace(';', '/') } else { $package }
                    Run $sdkmanager @($packagePath)
                }
            }
        }
        $installed = (cargo install --list) -join "`n"
        foreach ($tool in @(@('cargo-ndk','4.1.2','ndk'), @('cargo-deny','0.20.2','deny'), @('cargo-audit','0.23.0','audit'), @('cargo-fuzz','0.13.2','fuzz'))) {
            Need "$($tool[0]) $($tool[1])" ($installed -match "(?m)^$([regex]::Escape($tool[0])) v$([regex]::Escape($tool[1])):") { Run cargo @('install', $tool[0], '--version', $tool[1], '--locked') }
        }
        Need 'UniFFI bindgen 0.32.2' ($installed -match '(?m)^uniffi v0\.32\.2:') { Run cargo @('install', 'uniffi', '--version', '0.32.2', '--features', 'cli', '--bin', 'uniffi-bindgen', '--locked') }
        Push-Location (Join-Path $root 'apps/windows')
        try { Run npm.cmd @('ci') } finally { Pop-Location }
    } finally { Pop-Location }
}
foreach ($command in 'git','node','npm.cmd','rustc','cargo','cargo-ndk','cargo-deny','cargo-audit','cargo-fuzz','uniffi-bindgen') {
    $found = Get-Command $command -ErrorAction SilentlyContinue
    if (-not $found) { $problems.Add("Missing command: $command") } else { Write-Host "$command : $($found.Source)" }
}
foreach ($part in @('platforms/android-37.0/android.jar', 'build-tools/37.0.0/aapt2.exe', 'ndk/27.1.12297006/source.properties')) {
    if (-not (Test-Path (Join-Path $env:ANDROID_HOME $part))) { $problems.Add("Missing SDK component: $part") }
}
if (Get-Command rustup -ErrorAction SilentlyContinue) {
    $targets = (rustup target list --installed --toolchain 1.100.0) -join "`n"
    foreach ($target in @('aarch64-linux-android','armv7-linux-androideabi','x86_64-linux-android')) {
        if ($targets -notmatch [regex]::Escape($target)) { $problems.Add("Missing Rust target: $target") }
    }
    $components = (rustup component list --installed --toolchain 1.100.0) -join "`n"
    foreach ($component in @('clippy','rustfmt')) { if ($components -notmatch $component) { $problems.Add("Missing Rust component: $component") } }
    $installed = (cargo install --list) -join "`n"
    foreach ($entry in @('cargo-ndk v4.1.2:', 'cargo-deny v0.20.2:', 'cargo-audit v0.23.0:', 'cargo-fuzz v0.13.2:', 'uniffi v0.32.2:')) {
        if ($installed -notmatch [regex]::Escape($entry)) { $problems.Add("Required installed tool: $entry") }
    }
}
$adb = Join-Path $env:ANDROID_HOME 'platform-tools\adb.exe'
if (Test-Path $adb) { Run $adb @('devices', '-l') } else { $problems.Add('Missing adb') }
if ($problems.Count) { $problems | Write-Warning; throw 'Bootstrap incomplete. See messages above; rerun after resolving reported failures.' }

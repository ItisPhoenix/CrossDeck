param([switch]$Release)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$android = Join-Path $repo 'apps/android'
$manifest = Join-Path $repo 'crates/platform-android-bridge/Cargo.toml'
$jni = Join-Path $android 'app/src/main/jniLibs'
$generated = Join-Path $android 'app/build/generated/uniffi'
$profile = if ($Release) { 'release' } else { 'debug' }
$sdk=if($env:ANDROID_HOME){$env:ANDROID_HOME}else{Join-Path $env:LOCALAPPDATA 'Android/Sdk'}
$env:ANDROID_NDK_HOME=Join-Path $sdk 'ndk/27.1.12297006'
if(-not (Test-Path (Join-Path $env:ANDROID_NDK_HOME 'source.properties'))){throw 'Pinned Android NDK is missing; run scripts/bootstrap.ps1'}
$cargoArgs = @('ndk', '-t', 'arm64-v8a', '-t', 'x86_64', '-P', '31', '-o', $jni, 'build', '-p', 'platform-android-bridge', '--manifest-path', $manifest)
if ($Release) { $cargoArgs += '--release' }
& cargo @cargoArgs
if ($LASTEXITCODE -ne 0) { throw "cargo-ndk failed with exit code $LASTEXITCODE" }
$library = Join-Path $repo "target/aarch64-linux-android/$profile/libplatform_android_bridge.so"
if (-not (Test-Path $library)) { throw "Rust library was not produced: $library" }
New-Item -ItemType Directory -Force -Path $generated | Out-Null
$config = Join-Path $android 'uniffi-bindgen.toml'
& uniffi-bindgen generate $library --language kotlin --out-dir $generated --config $config
if ($LASTEXITCODE -ne 0) { throw "UniFFI binding generation failed with exit code $LASTEXITCODE" }
$expected = Join-Path $generated 'uniffi/platform_android_bridge/platform_android_bridge.kt'
if (-not (Test-Path $expected)) { throw "Expected generated Kotlin binding is missing: $expected" }
Write-Host "Built Android Rust bridge for arm64-v8a and x86_64; generated Kotlin bindings in $generated"

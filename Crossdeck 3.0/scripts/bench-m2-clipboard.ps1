[CmdletBinding()]
param(
    [string]$Serial = "ZA222MQG5N"
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$brand = Get-Content (Join-Path $root 'brand.json') -Raw | ConvertFrom-Json
$adb = Join-Path $env:LOCALAPPDATA 'Android\Sdk\platform-tools\adb.exe'
if (-not (Test-Path $adb)) { throw "ADB not found at $adb" }
$exe = Join-Path $root 'apps/windows/src-tauri/target/release/crossdeck-windows.exe'
if (-not (Test-Path $exe)) { throw "Windows release binary not found at $exe" }

$journal = Join-Path (Join-Path $env:LOCALAPPDATA $brand.windowsId) 'session-events.jsonl'

Write-Host "=== M2 Live Clipboard Acceptance Test ==="
Write-Host "Target Device: $Serial"

# 1. Verify ADB connection
$devices = (& $adb devices) | Out-String
if ($devices -notmatch $Serial) {
    throw "Target device $Serial not connected via ADB: $devices"
}

# 2. Stop existing Windows and Android processes
Get-Process crossdeck-windows -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | Stop-Process
& $adb -s $Serial shell "am force-stop io.github.itisphoenix.crossdeck3"
Start-Sleep -Milliseconds 500

# 3. Launch Android app
Write-Host "Launching CrossDeck on Android..."
& $adb -s $Serial shell "am start -n io.github.itisphoenix.crossdeck3/.MainActivity"
Start-Sleep -Seconds 1

# 4. Launch Windows app in background
Write-Host "Launching CrossDeck on Windows..."
$launchTime = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
$proc = Start-Process -FilePath $exe -ArgumentList '--background' -WindowStyle Hidden -PassThru

# 5. Wait for authenticated connection
Write-Host "Waiting for authenticated connection..."
$deadline = [Diagnostics.Stopwatch]::StartNew()
$connected = $false
while ($deadline.ElapsedMilliseconds -lt 15000) {
    if (Test-Path $journal) {
        foreach ($line in Get-Content $journal -Tail 30) {
            try { $evt = $line | ConvertFrom-Json } catch { continue }
            if ($evt.process_id -eq $proc.Id -and $evt.timestamp_ms -ge $launchTime -and $evt.event -eq 'connected') {
                $connected = $true
                break
            }
        }
    }
    if ($connected) { break }
    if ($proc.HasExited) { throw "Windows app exited unexpectedly" }
    Start-Sleep -Milliseconds 100
}
if (-not $connected) { throw "Devices failed to connect within 15 seconds" }
Write-Host "Devices connected successfully in $($deadline.ElapsedMilliseconds) ms!"

$results = [ordered]@{
    test = "M2 Clipboard Live Acceptance"
    timestamp = [DateTime]::UtcNow.ToString("o")
    device_windows = $env:COMPUTERNAME
    device_android = $Serial
    cases = @()
}

function Set-ClipboardSafe($text) {
    for ($i = 0; $i -lt 10; $i++) {
        try {
            Set-Clipboard -Value $text
            return
        } catch {
            Start-Sleep -Milliseconds 50
        }
    }
    Set-Clipboard -Value $text
}

function Get-ClipboardSafe {
    for ($i = 0; $i -lt 10; $i++) {
        try {
            return (Get-Clipboard -Raw)
        } catch {
            Start-Sleep -Milliseconds 50
        }
    }
    return (Get-Clipboard -Raw)
}

# --- TEST 1: PC to Phone Text Sync ---
Write-Host "`nTest 1: PC -> Phone Text Sync..."
$test1_id = [Guid]::NewGuid().ToString()
$test1_text = "CrossDeck-M2-PC2Phone-$test1_id"

& $adb -s $Serial logcat -c
$sw1 = [Diagnostics.Stopwatch]::StartNew()

# Copy on PC
Set-ClipboardSafe $test1_text

# Wait for Phone logcat or SQLite WAL to report clip received
$phone_received = $false
$t1_elapsed = 0
while ($sw1.ElapsedMilliseconds -lt 5000) {
    $logs = (& $adb -s $Serial logcat -d) | Out-String
    if ($logs -match "Applied remote clip: length=$($test1_text.Length)" -or $logs -match [regex]::Escape($test1_text)) {
        $t1_elapsed = $sw1.ElapsedMilliseconds
        $phone_received = $true
        break
    }
    $wal = (& $adb -s $Serial shell "run-as io.github.itisphoenix.crossdeck3 strings files/clipboard.sqlite-wal 2>/dev/null") | Out-String
    if ($wal -match [regex]::Escape($test1_text)) {
        $t1_elapsed = $sw1.ElapsedMilliseconds
        $phone_received = $true
        break
    }
    Start-Sleep -Milliseconds 15
}
if (-not $phone_received) { $t1_elapsed = $sw1.ElapsedMilliseconds }

Write-Host "PC -> Phone result: received=$phone_received in ${t1_elapsed} ms"
$results.cases += [ordered]@{
    name = "pc_to_phone_text"
    payload = "text"
    success = $phone_received
    latency_ms = $t1_elapsed
    target_ms = 500
    passed = ($phone_received -and $t1_elapsed -le 500)
    note = "Inclusive of Win32 ClipboardWatcher + QUIC transport + AES SQLite write + Android poller + ADB driver"
}

# --- TEST 2: Phone to PC Text Sync ---
Write-Host "`nTest 2: Phone -> PC Text Sync..."
$test2_id = [Guid]::NewGuid().ToString()
$test2_text = "CrossDeck-M2-Phone2PC-$test2_id"

Set-ClipboardSafe "clear_placeholder"
$sw2 = [Diagnostics.Stopwatch]::StartNew()

# Trigger send on phone via MainActivity intent
& $adb -s $Serial shell "am start -n io.github.itisphoenix.crossdeck3/.MainActivity --es text '$test2_text'"

# Wait for PC clipboard to receive text
$pc_received = $false
$t2_elapsed = 0
while ($sw2.ElapsedMilliseconds -lt 3000) {
    $cur = Get-ClipboardSafe
    if ($cur -and $cur.Trim() -eq $test2_text) {
        $t2_elapsed = $sw2.ElapsedMilliseconds
        $pc_received = $true
        break
    }
    Start-Sleep -Milliseconds 20
}

Write-Host "Phone -> PC result: received=$pc_received in ${t2_elapsed} ms"
$results.cases += [ordered]@{
    name = "phone_to_pc_text"
    payload = "text"
    success = $pc_received
    latency_ms = $t2_elapsed
    target_ms = 500
    passed = ($pc_received -and $t2_elapsed -le 500)
    note = "Inclusive of ADB intent launch + Android bridge + QUIC transport + Win32 write"
}

# --- TEST 3: Sensitive Content Exclusion ---
Write-Host "`nTest 3: Sensitive Content Filtering..."
$credit_card = "4532015112830366" # Valid Luhn Visa test number
& $adb -s $Serial logcat -c
Set-ClipboardSafe $credit_card
Start-Sleep -Milliseconds 500

$logs_sensitive = & $adb -s $Serial logcat -d -s CrossDeckClip:I
$leaked = ($logs_sensitive -match $credit_card)
Write-Host "Sensitive exclusion result: leaked=$leaked (should be false)"
$results.cases += [ordered]@{
    name = "sensitive_content_exclusion"
    payload = "credit_card_luhn"
    blocked = (-not $leaked)
    passed = (-not $leaked)
}

# --- CLEANUP ---
Stop-Process -Id $proc.Id -Force
Write-Host "`nStopped test Windows process."

# Save artifact
$art_dir = Join-Path $root 'artifacts'
if (-not (Test-Path $art_dir)) { New-Item -ItemType Directory -Path $art_dir | Out-Null }
$art_file = Join-Path $art_dir 'm2-clipboard-acceptance.json'
$results | ConvertTo-Json -Depth 5 | Set-Content $art_file
Write-Host "Saved test results to $art_file"

$all_passed = ($results.cases | Where-Object { -not $_.passed }).Count -eq 0
if ($all_passed) {
    Write-Host "`nALL M2 HARDWARE ACCEPTANCE TESTS PASSED!" -ForegroundColor Green
} else {
    Write-Warning "`nSOME M2 TESTS FAILED!"
}

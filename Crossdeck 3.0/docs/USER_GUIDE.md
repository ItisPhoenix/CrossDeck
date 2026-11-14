# M0 spike guide

This is a developer foundation, not a usable phone-link product. Feature tiles explicitly
say "Not implemented". Builds are unsigned; Windows may show Unknown Publisher. APK is
sideloaded and uses a separate v3 application id, preserving the existing v2 installation.

1. Run `pwsh -File scripts/bootstrap.ps1` on Windows. Inspect failures before continuing.
2. In this directory run `cargo test --workspace --locked` and `cargo xtask bench 1000`.
3. In `apps/windows`, run `npm ci`, `npm run check`, `npm run tauri dev`.
4. In `apps/android`, set JAVA_HOME and ANDROID_HOME, then run
   `./gradlew.bat :app:assembleDebug :app:lintDebug`. Install the debug APK with adb.

Both shells have theme and solid-surface switches. These are visual experiments only.
No pair/connect button is provided because pairing is M1.

For LAN measurements, build `xtask` on a second device, run
`cargo xtask quic-server <local-ip>:45454 <new-cert.der>` on the PC, copy the certificate
over a trusted channel and run `xtask quic-client <pc-ip>:45454 <cert.der> 1000` there.
Start the client within ten seconds. Do not substitute loopback or adb forwarding for LAN.

# Toolchain — verified 2026-11-14

Run from this directory using PowerShell 7:

```powershell
pwsh -File scripts/bootstrap.ps1
pwsh -File scripts/bootstrap.ps1 -CheckOnly
pwsh -File scripts/bootstrap.ps1 -SelfTest
```

Bootstrap detects existing tools, installs missing tools from official registries,
checks Google SDK archive checksum, accepts Android licenses, and leaves existing
SDK packages alone. It sets process-local JAVA_HOME/ANDROID_HOME; no local paths go
into Git. Fresh-machine installation was not tested; this host's repeat run passed.
If winget reports insufficient rights, run the same reported install command from
an elevated PowerShell, then rerun bootstrap. No administrator operation is required
for the checks once the toolchain exists.

| Tool | Verified version / configuration |
| --- | --- |
| Rust | 1.100.0 MSVC, rustfmt + clippy; rust-toolchain.toml pins it |
| Android Rust targets | aarch64-linux-android, armv7-linux-androideabi, x86_64-linux-android |
| Node / npm | 24.22.1 / 11.19.1 |
| JDK | Microsoft OpenJDK 17.0.21; Android build/lint passed under JDK 17 |
| Gradle / AGP | 9.4.1 / 9.1.1 |
| Kotlin Compose compiler | 2.2.10; AGP built-in Kotlin |
| Android | min 31, compile/target 37, Build Tools 37.0.0 |
| NDK | 27.1.12297006 |
| SDK command-line tools | 23.0; new Android CLI compatibility handled by bootstrap |
| C++ | Existing MSVC 14.44.35207; native build passed |
| WebView2 | 157.0.4341.46 |
| cargo-ndk / deny / audit / fuzz | 4.1.2 / 0.20.2 / 0.23.0 / 0.13.2 |
| UniFFI bindgen | 0.32.2, CLI only; no native bridge claimed |
| Tauri CLI / Rust | 2.12.4 / 2.12.5 |
| FFmpeg / FFplay | Existing external 8.1.1 full build; developer media spike only |

Cargo.lock, native-host Cargo.lock, package-lock.json and Gradle lockfiles pin resolved
dependencies. No signing credentials are needed for M0. cargo-fuzz execution requires
a suitable nightly toolchain and supported fuzz host; M0 installs the CLI but does not
claim a fuzz campaign.

The media spike additionally needs FFplay on PATH. Official FFmpeg project download
page links to Windows builds; this host has the external Gyan build via winget. It is
not linked into or redistributed with the MIT application.

Dependency licenses/provenance and deliberate platform pivots: [DECISIONS](../DECISIONS.md).

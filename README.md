# CrossDeck 3.0

MIT-licensed, local-first Android + Windows ecosystem. M1 device-connection foundation.

Implemented locally: persistent device identities, encrypted SQLite trust, two-screen
numeric comparison, mutual TLS over QUIC with TCP fallback, LAN discovery, automatic
reconnect, revoke, tray/foreground lifecycle and native device-management screens.

Clipboard, file transfer, phone browsing, mirroring and Deck parity remain future
milestones. Placeholder crates are not implemented features.

Current acceptance: [STATUS.md](STATUS.md). Decisions and limitations: [DECISIONS.md](DECISIONS.md).
Start with [toolchain](docs/TOOLCHAIN.md), [user guide](docs/USER_GUIDE.md),
[architecture](docs/ARCHITECTURE.md), [protocol](docs/PROTOCOL.md) and [security](docs/SECURITY.md).

- Rust checks: `cargo test --workspace --locked`
- Windows: `cd apps/windows`, `npm ci`, `npm run tauri dev`
- Android: set JAVA_HOME/ANDROID_HOME, then `apps/android/gradlew.bat :app:assembleDebug :app:lintDebug`
- Build helper generates real native libraries and UniFFI bindings; SDK/NDK pins are documented.
- Benchmarks: `scripts/bench-m1-startup.ps1`, `scripts/bench-m1-wifi.ps1` (physical test device required).

Measured WiFi reconnect p95 is 704 ms after Android's native network callback. Including
radio reassociation, it is 8240 ms on the test phone; both values are published, not hidden.
Unsigned Windows builds may show Unknown Publisher. Android APKs are sideloaded.

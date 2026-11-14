# Changelog

## v3.0.0-m1 — 2026-11-14

Milestone 1: Identity, pairing, discovery, and automatic reconnection.
- Pinned mutual TLS 1.3 QUIC with mutual TLS 1.3 TCP fallback.
- Ed25519 identity keys and certificate fingerprints with SHA-256 identity IDs.
- Bilateral numeric comparison pairing using TLS 1.3 key exporter (RFC 8446) with 3 pairing gestures.
- Encrypted SQLite trust store with AES-256-GCM row encryption; DPAPI master key wrapping on Windows, Android Keystore wrapping and AtomicFile durability on Android.
- Discovery via mDNS-SD, active subnet probes, and cached addresses, supplemented by optional anonymous BLE nudge.
- Platform lifecycle resilience: Android Foreground Service, BOOT_COMPLETED receiver, and NetworkCallback; Windows tray lifecycle, single-instance mutex, PowerWatcher suspend/resume probe, and NetworkWatcher route readiness (`GetBestRoute2`).
- Zero-tap automatic reconnection under 2 seconds verified across physical Android reboot, Windows S3 sleep/wake, and Windows PC physical reboot.
- Native device management UI on Tauri 2/Svelte 5 (Windows) and Jetpack Compose (Android) with dark/light themes, Inter typography, and Lucide icons.
- No M2 features (clipboard, file transfer, screen mirroring, input deck) released.

## v3.0.0-m0 — 2026-11-14

Rust workspace, shared metadata/tokens, strict QUIC measurement probe, native glass UI
spikes and build foundations. Exploratory milestone accepted with documented prototype pivots; see STATUS.md. No production link features are released.

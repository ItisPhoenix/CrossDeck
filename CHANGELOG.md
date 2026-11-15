# Changelog

## v3.0.0-m3 — 2026-11-15

Milestone 3: High-speed, resumable, peer-to-peer file and folder transfer with cryptographic integrity verification.
- Bidirectional Windows <-> Android file and folder transfers preserving full directory hierarchy, file sizes, and metadata.
- Resumable transfers: automatic resume offset negotiation via `TransferAccept`, temporary `<file>.part` staging, and atomic rename upon verified completion.
- Large-file support: 64-bit offsets (`u64`) throughout, chunked streaming (64 KB–2 MB) with bounded memory footprint supporting files >= 20 GB.
- Cryptographic integrity verification: dual concurrent streaming hashers computing whole-file SHA-256 and BLAKE3, plus per-chunk verification.
- Transfer priority & scheduling: Quinn stream prioritization (High = 5, Normal = 0, Low = -5), guaranteeing zero starvation of real-time clipboard updates.
- Transfer controls: interactive pause, resume, and cancellation commands with sliding-window `SpeedTracker` computing accurate bytes/sec and ETA.
- Security boundaries: strict path traversal rejection (`..`, absolute paths, drive letters), NT Alternate Data Streams rejection (`:`), Windows reserved device names rejection (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`), and automatic conflict renaming.
- Windows Explorer integration: native right-click context menu "Send with CrossDeck" under `HKCU\Software\Classes\*\shell\CrossDeck` and `Directory\shell\CrossDeck`.
- Android Share Target integration: `ACTION_SEND` and `ACTION_SEND_MULTIPLE` intent filters with MIME `*/*` in `AndroidManifest.xml`, automatic content URI staging and file transfer invocation.
- Native UI integration with M-UI design system:
  * Windows Shell (Svelte 5 / Tauri 2): Dedicated Files tab with active transfer progress card, speed indicator, ETA, pause/resume/cancel controls, file picker and drag-and-drop zone, Explorer context menu toggle, and transfer history list with "Open" and "Show in Folder" actions.
  * Android Shell (Jetpack Compose / Material 3): Dedicated Files tab (📁), live transfer card, priority selector, document picker, download directory path, and transfer history list with FileProvider integration.
- Verification & Local CI:
  * 100% green local workspace tests: 12 session integration tests (including bidirectional file/folder preservation, interrupted transfer resume, large file 64-bit support and concurrent clipboard non-starvation, and 10,000-item soak test), 9 transfer crate tests, and Explorer registry roundtrip tests.
  * Android debug APK built (`:app:assembleDebug`), lint verified (`:app:lintDebug`), and unit tests passed (`:app:testDebugUnitTest`).
  * Windows frontend `npm run check`, `npm run build`, and `npm test` passed.
  * Installed and verified on physical Moto g85 5G over ADB; verified UI screenshots and `ACTION_SEND` intent handling.
  * Zero hosted GitHub Actions minutes consumed.

## v3.0.0-m-ui — 2026-11-15

Milestone M-UI: Unified design system and UX foundation for Windows and Android.
- Cross-platform shared design tokens in `design/tokens.json`:
  * Typography: Inter variable font hierarchy with strict optical sizes and weights.
  * Theme modes: Light, Dark, AMOLED-black, and System-follow modes.
  * 8-accent palette: Default Blue, Purple, Emerald, Amber, Rose, Cyan, Indigo, and Orange with active indicators.
  * Contrast verification: WCAG AA (>= 4.5:1) compliance tested and enforced across all theme/surface combinations (`scripts/config.test.mjs`).
  * Fluid motion tokens: OriginOS-inspired spring dynamics (stiffness 320, damping 28, press scale 0.98, duration 180 ms).
  * Automated synchronization across web and Android native assets via `scripts/sync-config.mjs`.
- Windows Shell UI (Svelte 5 / Tauri 2):
  * Apple glass clarity: restrained 1px inner border highlights, layered shadows, glass backdrops on floating bars, near-solid content cards.
  * Reusable component library: `ConnectionPill`, `LiveTile`, `Modal` (with focus trapping & Escape dismiss), `SearchInput`, `AccentPicker`, `EmptyState`.
  * Multi-section responsive navigation: Link (Dashboard with live widgets), Clipboard (search, filter, pin/delete, preview dialog), Devices (3-step pair, codes, revoke), Deck (macro-pad preview scaffold), Settings (theme, 8 accents, transparency, autostart, privacy rules).
  * Window overflow resolution: Pinned sidebar navigation and responsive truncation preventing horizontal and vertical viewport overflow.
- Android Shell UI (Jetpack Compose / Material 3):
  * Samsung One UI thumb-reachability structure with bottom navigation and responsive collapsing header hierarchy.
  * Dynamic `CrossDeckTheme` supporting System/Light/Dark/AMOLED and user-selected accent palette.
  * Reusable Compose components: `ConnectionPill`, `OneUiHeader`, `CrossDeckCard`, `LiveTileCard`, `SearchField`, `AccentSelector`, `EmptyStateView`.
  * Complete screen implementations for Link, Clipboard, Devices, Deck, and Settings.
- Design-Only Future Feature Specifications:
  * `docs/design/link-dashboard.md`: Telemetry, live tile layout, and reflow.
  * `docs/design/deck-macro-pad.md`: Dial strip, grid reflow, action model, multi-action longpress.
  * `docs/design/files-and-phone-browser.md`: Lazy drag-and-drop, Drop Edge, Phone Tray, share target (M3/M4).
  * `docs/design/notifications-and-proximity.md`: Toast routing, inline reply, proximity calibration wizard (M5).
  * `docs/design/screen-mirroring.md`: 1080p60 low-latency rendering, glass floating toolbar, touch injection (M6).
  * All future features explicitly marked as design specifications without claiming functional implementation.
- Transport & Frame limit fix:
  * Increased `MAX_FRAME` in `session::wire`, `tcp::MAX_PAYLOAD`, and `channel::recv.read_to_end` to 16 MiB, accommodating large 5MB image transfers and base64 payloads without truncation or stream reset.
- Verification & Local CI:
  * Passed all local CI checks: `cargo fmt`, `cargo clippy`, `cargo test` (47 tests passed), `cargo deny`, `cargo audit`, Svelte check (0 errors, 0 warnings), Vite build, Android assembleDebug and lintDebug (0 errors).
  * Zero hosted GitHub Actions minutes consumed.
  * No M3 or later functionality implemented.

## v3.0.0-m2 — 2026-11-15

Milestone 2: Real-time bidirectional clipboard synchronization, encrypted history, search, and privacy protection.
- Bidirectional synchronization for Text, HTML, URLs, Images (`PNG`, `CF_DIBV5`, `CF_DIB`, `FileProvider`), and Files/Folders (`CF_HDROP`).
- Image format priority over plain text on Windows to eliminate misdetection of copied images with URLs/alt text.
- Encrypted SQLite clipboard history with AES-256-GCM row encryption and Postcard binary serialization; previews and search index encrypted at rest with zero plaintext on disk; transactional lossless migration (`migrate_legacy_previews`) with rollback protection and `VACUUM` WAL purge.
- Safe Unicode handling via `safe_truncate_chars` preventing panics on character boundary slicing across multilingual and emoji strings.
- Full-text search and filtering across clips with instant item pinning, deletion, and selective clearing.
- Sensitive content protection: Luhn algorithm credit card filtering and Windows privacy flags (`CanIncludeInClipboardHistory`, `ExcludeClipboardContentFromMonitorProcessing`).
- Android privacy sanitization: completely removed raw clipboard text and image contents from Android logcat logs.
- Android concurrency: replaced global mutex in `CrossDeckApplication.kt` with lock-free double-checked reads and fine-grained init locking, unblocking concurrent clipboard waits.
- Echo loop prevention: bidirectional `EchoDetector` with bounded LRU caches (500 items), Windows local write hash suppression, and Android label/timestamp suppression.
- High-throughput queueing & backpressure: 20,000-capacity bounded `clipboard_rx_queue` with dual `Condvar` signaling and explicit backpressure timeout errors, eliminating item loss during bursts beyond 10,000 items.
- Windows image decoding & conversion: native Windows Imaging Component (WIC) PNG/JPEG to 32-bit BGRA DIB conversion and DIB-to-BMP `BITMAPFILEHEADER` generation for universal paste support (Paint, Word, Discord, browsers, Android).
- Windows transport reliability: safe port range probing avoiding Hyper-V dynamic port exclusion collisions (`WSAEACCES` 10013) and 15-second frame timeouts for large image transfers.
- Windows UI layout fix: resolved flexbox container overflow where main content extended outside the window bounds; pinned sidebar navigation and responsive truncation.
- 10,000-item soak test passed with 0 losses, 0 duplicates, and 0 echo loops.
- Real hardware acceptance passed on Moto g85 5G + Windows 11 PC (PC->Phone: 491 ms, Phone->PC: 184 ms, sensitive filter: 100% blocked).
- Full local CI suite (formatting, clippy, cargo test, security audits, sbom, android lint) passed without using hosted GitHub Actions minutes.
- No M3 features (file transfer engine, media streaming, deck input) released.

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

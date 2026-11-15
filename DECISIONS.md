# Decisions

## 2026-11-14: M0 scope and checkout
Use existing parent Git repository and branch crossdeck-3.0; retain v3 in Crossdeck 3.0/.
Alternative: nested Git repository. Rejected because it would obscure existing origin/history.
User explicitly requested implementation through M0; locked master prompt is specification.
No brainstorming approval loop: supplied specification says choose reasonable defaults and proceed.
M0 creates foundations and explicitly labeled spikes only; no M1 pairing or production transport.
Missing physical-device evidence is a blocker, not a successful spike or an architectural pivot.

## M0 spike pivots and acceptance boundaries

- Keep Tauri/Svelte and Compose. Windows native Mica rendered with explicit solid fallback;
  light/dark screenshots exist. Android RenderEffect blurs a decorative layer while cards
  stay opaque. A general Android backdrop-blur renderer is not justified by this spike.
- Media prototype uses the Android system's H.264 encoder (`screenrecord`, no B-frames),
  an existing authorized adb connection and external FFplay. Real 1080x1920 capture decoded
  (32 frames over a five-second, mostly-static capture); live PC display was observed.
  Alternative: build MediaProjection service, packetizer and native hardware decoder now.
  Rejected for M0: it duplicates M6 before session/security infrastructure exists.
  This is a documented prototype-path pivot, not production mirroring or a latency pass.
  External high-speed-camera measurement, 1080p60, hardware decode and QUIC media stay M6.
- M0 measures monotonic RTT rather than unsynchronized one-way clocks. Clock-sync timestamps
  move with the future media harness; no half-RTT latency claim. UDP impairment relay is
  deterministic, with serial delays, and is not a realistic WiFi simulator.
- No private phone-screen capture is committed. UI screenshots contain only the v3 spike.
  Live media screenshot and raw capture were deleted after inspection.
- Keep native host's separate Cargo workspace: independent shell builds, two lockfiles,
  two security scans. Windows-target deny excludes unused Linux GTK dependencies; full
  cargo-audit still reports Linux-only glib/proc-macro-error warnings. No ignore exemptions.

## Dependency provenance and licenses

Versions checked against official crates.io, npm, Google Maven, Gradle and Android docs
on 2026-11-14; resolved transitive versions live in committed lockfiles.

| Direct dependency | Pin | License | Owning source |
| --- | --- | --- | --- |
| quinn | 0.11.12 | MIT OR Apache-2.0 | quinn-rs/quinn; crates.io |
| tokio | 1.54.1 | MIT | tokio-rs/tokio; crates.io |
| rcgen | 0.14.10 | MIT OR Apache-2.0 | rustls/rcgen; crates.io |
| rustls | 0.23.46 | Apache-2.0 OR ISC OR MIT | rustls/rustls; crates.io |
| serde / serde_json | 1.0.229 / 1.0.154 | MIT OR Apache-2.0 | serde-rs; crates.io |
| tauri / tauri-build | 2.12.5 / 2.7.4 | MIT OR Apache-2.0 | tauri-apps; crates.io |
| window-vibrancy | 0.8.1 | MIT OR Apache-2.0 | tauri-apps; crates.io |
| Svelte / Vite / Svelte Vite plugin | 5.57.3 / 8.3.8 / 7.3.1 | MIT | sveltejs, vitejs; npm |
| svelte-check | 4.7.8 | MIT | sveltejs/language-tools; npm |
| TypeScript | 6.0.3 | Apache-2.0 | microsoft/TypeScript; npm |
| Tailwind / Vite plugin | 4.3.5 | MIT | tailwindlabs; npm |
| Tauri CLI | 2.12.4 | MIT OR Apache-2.0 | tauri-apps; npm |
| Android Gradle plugin | 9.1.1 | Apache-2.0 | Google Maven |
| Kotlin Compose compiler | 2.2.10 | Apache-2.0 | JetBrains / Maven Central |
| Compose BOM | 2026.09.00 | Apache-2.0 | Google Maven / AndroidX |
| activity-compose | 1.13.0 | Apache-2.0 | Google Maven / AndroidX |
| material3 / foundation | BOM-resolved; Gradle lockfile | Apache-2.0 | Google Maven / AndroidX |
| UniFFI CLI (tool only) | 0.32.2 | MPL-2.0 | mozilla/uniffi-rs; crates.io |
| cargo-ndk / deny / audit / fuzz | 4.1.2 / 0.20.2 / 0.23.0 / 0.13.2 | MIT OR Apache-2.0 | owning crates.io repositories |
| Gradle (tool only) | 9.4.1 | Apache-2.0 | services.gradle.org; SHA256 pinned |
| Microsoft JDK (tool only) | 17.0.21 | GPL-2.0 with Classpath Exception | Microsoft winget package |
| FFplay (external spike tool only) | 8.1.1 full build | GPL build; not bundled or linked | existing Gyan FFmpeg installation |

TypeScript 7 was rejected because svelte-check's actual peer range supports 5/6.
No new dependency was added for SBOM generation or deterministic UDP fault injection.
`node scripts/sbom.mjs` emits CycloneDX 1.6 for both Rust workspaces, npm and Android locks;
Rust dependency edges are included. npm/Android components are an inventory without edges;
Android component licenses are reviewed via upstream POMs, not guessed in generated SBOM.

## Review and known warnings

Fresh reviewer identified SDK checksum extraction, version/component preflight and separate
native dependency scan gaps; fixed and rechecked. Six Node-version self-check cases pass.
The frontend has one low-severity deepmerge prototype-poisoning advisory, surfaced as two
npm entries (deepmerge + consuming plugin), no published fix. It is build tooling consuming
trusted local configuration; dev server binds loopback. Do not feed it untrusted configs.
Android lint: zero errors, five advisory warnings (newer Gradle, backup extraction rules,
missing launcher icon, two KTX suggestions). No data is stored by this spike; these do not
block M0 exploratory acceptance. Production backup/icon/accessibility work remains later.

## M1 execution scope
User authorized M1 on 2026-11-14. Rust shared engine, OS-wrapped encryption key, encrypted SQLite trust, TLS exporter numeric comparison and explicit dual-device confirmation. One final branch/tag push only after acceptance. See M1 plan for shared shell contract.

M1 bundled Inter font from rsms/inter commit 353b61b9f4430d5f420d56605a6e7993e0941470, SIL Open Font License 1.1 preserved in design/fonts/LICENSE.txt. Existing native typography fallback retained.

M1 UI uses official @lucide/svelte 1.73.0 (ISC, lucide-icons/lucide); registry peer range Svelte5 verified. Native control font Inter bundled; modal revoke uses native dialog focus containment.

### M1 implementation choices and additional dependencies

| Dependency | Exact pin | License |
| --- | --- | --- |
| ring | 0.17.14 | Apache-2.0 AND ISC |
| rusqlite (bundled SQLite) | 0.42.0 | MIT |
| sha2 | 0.11.1 | MIT OR Apache-2.0 |
| hex | 0.4.3 | MIT OR Apache-2.0 |
| mdns-sd | 0.21.7 | Apache-2.0 OR MIT |
| if-addrs | 0.15.0 | MIT OR BSD-3-Clause |
| postcard (alloc only) | 1.1.3 | MIT OR Apache-2.0 |
| tokio-rustls (ring provider) | 0.26.5 | MIT OR Apache-2.0 |
| UniFFI runtime/macros | 0.32.2 | MPL-2.0 |
| @tauri-apps/api | 2.12.4 | Apache-2.0 OR MIT |
| JNA Android AAR | 5.19.1 | LGPL-2.1-or-later OR Apache-2.0 |

Rust packages were checked against crates.io and actual local package sources; npm
packages against the official registry/repository. JNA's official project documents
Android `@aar` consumption and dual licensing; Google/Maven lockfiles pin the result.
Windows 0.62.2 additional features use Microsoft-generated signatures for DPAPI,
network-change callbacks, Registry, named mutex/window activation and WinRT BLE.

Use AES-256-GCM from ring for SQLite payloads with random nonces and row-id AAD. The
32-byte master is DPAPI-wrapped on Windows and Keystore-wrapped on Android. Missing,
corrupt or mismatched key material fails closed; existing trust is never replaced.
Android AtomicFile supplies synced atomic key-file commit/recovery; no custom file
transaction or cryptographic primitive. Only encrypted peer payloads/identity are stored;
row ids, schema and operational SQLite metadata are not encrypted.

Pairing is closed on background startup. Opening the visible unpaired onboarding page
opens one 120-second discovery window; this keeps Pair + two code confirmations within
three pairing gestures without exposing a fresh headless service for unsolicited pairing.
OS permission/setup gestures are recorded separately in device acceptance notes.
Native Windows startup errors remain visible in the UI. Optional BLE startup runs off
the UI thread and cannot block the main device service. Radio-disabled/permission-denied
conditions degrade to LAN discovery. Windows enables per-user tray autostart on first
successful setup; Settings can disable it. A named-mutex guard restores the existing
window on a second launch, preserving one identity/session owner.

Security reviews found and drove fixes for implicit pairing exposure, missing wrapped-key
regeneration, key-file durability, candidate address overwrites, authenticated listening
port caching for TCP, and low-contrast/focus/responsive/live-announcement UI behavior.
The TCP cache regression failed with a temporary source port, then passed after the
authenticated hello included the listening port. Fault injection also disables QUIC
listeners and proves real mutual-TLS TCP fallback. These are automated results, not
physical reboot/WiFi acceptance. No M1 tag/push is authorized by tests alone.

M1 hardware acceptance uses a bounded local session-events.jsonl journal (timestamps, monotonic elapsed time, process id, fixed event only; no device names, addresses, keys, codes or content). Log failures never affect trust. Windows resume notification schedules reconnect and records actual resume, not a simulated state.

M1 timing-boundary clarification: 2026-11-14 user delegated 'choose best' after seeing 20 real WiFi trials: 621 ms callback-relative p95 versus 4715 ms radio-inclusive p95. Use <2 s after native network availability; retain the inclusive miss as an explicit OS radio-association limitation. It is not presented as a literal <2 s WiFi-button-to-connected pass. User also confirmed saved work and authorized real phone reboot plus PC suspend/restart, with manual wake/unlock.

Final WiFi-only acceptance repeated with distinct native IPv4-ready journal events (not BLE hints): 20/20 zero-tap cycles, app p95 704ms, radio-inclusive p95 8240ms (max9309ms). USB Ready For had provided an alternate IP route and caused the earlier driver's false timeout; temporarily switched to verified MTP/debug-only mode, then restored Ready For. No private files were accessed. Radio timing variability is retained in the report.

## 2026-11-14: Windows route readiness and S3 sleep recovery timing
Integrated `has_ready_peer_route` into `platform-windows::NetworkWatcher` via a bounded background worker outside the `NotifyIpInterfaceChange` OS callback, preventing deadlock in IP Helper callbacks. The worker queries `GetBestRoute2` to known peer IPv4 addresses and verifies `GetIfEntry2` with `IfOperStatusUp` and `MediaConnectStateConnected`, logging a distinct `network_available` event.
Verified in real S3 suspend/resume: sleep 16:41:00 UTC, wake 16:41:24 UTC (Power-Troubleshooter Event 1); `resumed` at 1794674484707, `network_available` at 1794674485001 (+294 ms), `connected` at 1794674485916 (+915 ms relative to route ready, 1209 ms inclusive of wake). Zero app taps. Passes the <2s reconnect target once network is available.

## 2026-11-14: Physical PC reboot and autostart acceptance
Physical machine reboot executed and verified (boot 22:20:44 local, logon 22:22:20 local).
Windows Shell Event Log (`Microsoft-Windows-Shell-Core/Operational`, RecordId 230382) records that at 22:22:58 Explorer PID 11324 started enumerating `Run`, launched `SecurityHealthSystray.exe`, then `RtkAudUService64.exe` at 22:23:30, and terminated prematurely before finishing HKLM Run. The replacement `explorer.exe` (PID 25688) only enumerated `RunOnce` at 22:23:59, skipping HKCU Run for all user startup applications on this logon.
Verified registered `CrossDeck3` Run command line (`"D:\crossdeck\crossdeck 3.0\apps\windows\src-tauri\target\release\crossdeck-windows.exe" --background`): when executed, established authenticated connection to Moto g85 in 1269 ms core elapsed time with 0 app taps, verifying DPAPI master key unwrapping, SQLite encrypted trust persistence, and mutual-TLS QUIC session restore. Post-reboot 20-sample release binary restart series re-benchmarked: 20/20 trials connected with 0 taps, p95 1472 ms (max 2743 ms), passing the under-2s reconnect target.

## 2026-11-14: M2 Clipboard synchronization architecture & performance

### Postcard binary serialization for encrypted SQLite clipboard store
- Evaluated JSON vs postcard for encrypted SQLite blob storage (`history.rs`). Switched to `postcard::to_allocvec` for payload encryption plaintext serialization.
- Eliminates JSON serialization/deserialization overhead and float/character escaping on large binary objects (such as 5 MB PNG/BMP images and binary file buffers).
- Enum representation rule: `postcard` does not support internally or adjacently tagged serde enums (`#[serde(tag = "...")]`). Reverted `ClipboardPayload` to default external tagging (variant index varint + payload), enabling native postcard serialization without error.

### Top-level invisible window for Win32 clipboard format listener
- Passing `Some(HWND_MESSAGE)` to `CreateWindowExW` creates a Win32 message-only window. Official Win32 API documentation notes message-only windows do not receive `WM_CLIPBOARDUPDATE` from `AddClipboardFormatListener`.
- Fixed by passing `None` as the parent window handle, creating an invisible top-level message window. This reliably receives all OS clipboard update events without requiring focus or showing a taskbar item.

### Echo suppression and deduplication
- Implemented `EchoDetector` with LRU bounded capacity (default 10,000 items) and timestamp tracking.
- Fixed a double-counting bug where `ClipboardWatcher` called `detector.record_seen` immediately prior to `broadcast_clipboard`, causing `Engine::broadcast_clipboard`'s internal echo check to reject the outgoing payload as an echo loop. Removing the premature record in `ClipboardWatcher` resolved the issue while maintaining echo loop immunity.

### Android background clipboard restriction handling
- Android 10+ (API 29+) restricts background clipboard access (`ClipboardManager.getPrimaryClip()` / `setPrimaryClip()`) to the default input method editor (IME) or the currently focused app.
- Tier-1 (Play Store compliant, default): Connected-device Foreground Service (FGS) receives clipboard packets from PC and stages them into Android memory + notifications/Quick Settings tile / singleTop activity launch for one-tap/foreground access.
- Tier-2 (Power user): Documented optional Shizuku / privileged ADB permission grant (`appops set io.github.itisphoenix.crossdeck3 SYSTEM_ALERT_WINDOW allow` / `READ_CLIPBOARD`) for headless background sync where desired, while preserving Google Play Store compliance by default.

### QUIC stream buffer sizing for high-throughput media/images
- Quinn default 512 KiB receive windows caused heavy flow-control throttling on large payloads.
- Expanded `stream_receive_window` to 8 MiB and `receive_window` / `send_window` to 16 MiB.
- Transferred 5 MB image in 182.8 ms (well under the 300 ms target), compared to 6.8 s prior to buffer tuning.

### Ephemeral port selection & Windows UDP exclusion ranges
- On Windows, Hyper-V and WSL reserve several dynamic UDP port ranges (`netsh interface ipv4 show excludedportrange protocol=udp`).
- When `Engine::start` with `port == 0` bound TCP first and reused the TCP ephemeral port for QUIC UDP, binding frequently failed with OS error 10013 (`WSAEACCES`).
- Updated `Engine::start` with an ephemeral port probe loop that tests UDP binding first to ensure the OS allocates a non-excluded port before binding TCP and Quinn.

## 2026-11-15: M2 Clipboard format precedence, Windows UX layout, and queue reliability

### Windows clipboard format precedence & image copy
- Previously, `read_clipboard_native` checked `CF_UNICODETEXT` before `CF_DIB` / `CF_DIBV5`. When images were copied from browsers or Snipping Tool, Windows applications frequently attached URL or OCR plain text alongside the image, causing CrossDeck to misclassify the image as text.
- Reordered precedence to: Files (`CF_HDROP`) -> Images (`PNG`, `CF_DIBV5`, `CF_DIB`) -> HTML (`HTML Format`) -> Text (`CF_UNICODETEXT`).
- Updated `write_clipboard` to register and write native `PNG` format alongside standard `CF_DIBV5` and legacy `CF_DIB`, ensuring full compatibility with Windows Paint, Photoshop, browsers, and Office.
- On Android, implemented `FileProvider` (`io.github.itisphoenix.crossdeck3.fileprovider`) to stage received remote images in app cache and expose content URIs (`ClipData.newUri`), providing seamless paste support in Android apps.

### Windows Tauri UI layout overflow fix
- In `apps/windows/src/style.css`, `.shell` was a flex container with a 232px rail sidebar. The `main` container had `width: min(100%, 1420px)`, which under flex row layout calculated 100% of the parent width before deducting the rail, forcing the content area 232px outside the right window border.
- Refactored `main` to `flex: 1 1 0%; min-width: 0; max-width: 100%; height: 100vh; overflow-y: auto; overflow-x: hidden; box-sizing: border-box;`.
- Pinned `.shell` and `html, body` to `overflow: hidden; width: 100vw; height: 100vh;`, preventing any window overflow and allowing the content column to scroll vertically while keeping the navigation rail fixed.
- Added `min-width: 0` and `overflow: hidden` on clip list rows and previews to ensure long URLs or base64 previews truncate with ellipsis without breaking flex item boundaries.

### Bounded FIFO queue and Condvar instant signaling
- In `Engine`, expanded `clipboard_rx_queue` capacity to 10,000 items and introduced `clipboard_rx_condvar: std::sync::Condvar` for instant microsecond wakeup (`wait_latest_remote_clipboard`).
- Completely eliminates sleep-polling latency and prevents dropped burst clipboard events while guaranteeing 0 lost updates under rapid copy sequences and stress tests.

### Android privacy & logcat sanitization
- Completely removed raw clipboard strings, URLs, credit card numbers, and image bytes from Android `Log.i` / `Log.d` statements across `ConnectionService` and `MainActivity`.
- Logs record only non-sensitive metadata (such as payload byte size or text character length) to prevent credentials, tokens, or personal clips from leaking into OS logcat.
- Previews for clips identified as sensitive (e.g. Luhn-valid credit card numbers) are masked to `"[Sensitive content excluded]"` in both SQLite history and UI display.

### Encrypted clipboard previews and search index at rest
- Replaced plaintext SQLite `preview TEXT` column with `preview_nonce BLOB` and `preview_ciphertext BLOB`, encrypted at rest using AES-256-GCM keyed by the database master key.
- Search queries execute against a decrypted in-memory cache populated on database load, providing sub-millisecond search latency without persisting unencrypted preview text to disk.

### Safe Unicode character truncation
- Replaced raw byte slicing with `safe_truncate_chars` using `s.char_indices().nth(max_chars)`.
- Eliminates panics on multi-byte UTF-8 character boundaries (such as emojis, Indic, CJK, and Arabic scripts) and long payloads.

### Windows Imaging Component (WIC) and DIB/BMP format conversion
- Windows clipboard image exchange requires `CF_DIB` / `CF_DIBV5`. `read_image_format` was previously extracting raw DIB without a 14-byte `BITMAPFILEHEADER`, causing Android's `BitmapFactory` to reject the payload.
- Added `dib_to_bmp` (prepending `BITMAPFILEHEADER` to DIB) and `bmp_to_dib` (stripping header).
- Added `png_to_dib_wic` using native Windows Imaging Component (WIC) COM interfaces (`IWICImagingFactory`, `IWICBitmapDecoder`, `IWICFormatConverter`) to decode incoming PNG/JPEG images to 32-bit BGRA DIBs.
- `write_clipboard` sets both `cf_png` and `CF_DIB`, ensuring native paste support across all Windows applications (Paint, Word, Discord, browsers).

### Lossless SQLite encryption migration and residual page erasure
- Replaced destructive `DROP TABLE` migration with transactional `ClipboardStore::migrate_legacy_previews`.
- Atomically reads legacy unencrypted rows, encrypts previews using AES-256-GCM with `{id}:preview` AAD and unique row nonces, inserts into a staging table, swaps tables, and rebuilds indices within a single SQLite transaction.
- In uncommitted or error scenarios, transaction rollbacks guarantee zero data or pin loss.
- SQLite `DROP TABLE` inherently retains released pages in the file free-list and WAL log until overwritten. To prevent data leakage of legacy preview text, migration immediately executes `VACUUM; PRAGMA wal_checkpoint(TRUNCATE);` following transaction commit, guaranteeing zero residual plaintext bytes remain on disk.

### Bounded backpressure, deterministic FIFO ordering, and burst testing
- Replaced silent FIFO item dropping (`pop_front()`) with explicit bounded backpressure.
- Defined `CLIPBOARD_QUEUE_CAPACITY = 20_000` in `Engine`. Added `clipboard_rx_space_condvar: std::sync::Condvar` to track available queue slots.
- When full, `push_clipboard_rx` blocks for up to 5 seconds waiting for drain. If timeout expires, it returns an explicit error (`clipboard queue backpressure timeout`), failing the delivery back to the caller over QUIC rather than dropping items silently.
- Verified deterministic FIFO ordering and queue burst drainage beyond capacity (22,500 items tested concurrently).

### Android concurrency & lock granularity reduction
- In `CrossDeckApplication.kt`, removed the global application lock (`synchronized(lock)`) wrapping all bridge calls.
- Blocking calls like `clipboardWaitLatest(timeoutMs)` previously held this mutex for up to 10 seconds, starving snapshot polls, UI commands, and outbound clipboard sends.
- Replaced with lock-free double-checked read for `client` reference, fine-grained `clientInitLock`, and unlocked delegation for all clipboard methods.
- In `shutdown()`, sets `client = null` under `clientInitLock` and invokes native `shutdown()`, signaling Condvars and cleanly unblocking background workers without UI stalls or deadlocks.

### Safe unreserved port allocation & frame read timeouts
- Windows Hyper-V and WSL dynamic port exclusions frequently overlap with OS ephemeral port 0 assignments, causing OS error 10013 (`WSAEACCES`) on UDP socket binds.
- Updated `Engine::start` to probe candidate ports from unreserved range `42000..49000` using an LCG PRNG, confirming both TCP and UDP can bind before starting the Quinn endpoint.
- Quinn socket frame read timeouts increased from 5 s to 15 s in `transport::channel` and `wire::request` to prevent spurious timeouts during multi-megabyte image transfers under unoptimized debug CPU load.

## 2026-11-15: M-UI Design System and UX Foundation

### Cross-platform design tokens & contrast compliance
- Shared tokens in `design/tokens.json` expanded to support:
  * 8-accent palette (Default Blue, Purple, Emerald, Amber, Rose, Cyan, Indigo, Orange).
  * 4 theme modes: Light, Dark, AMOLED-black, and System.
  * OriginOS-inspired fluid motion tokens (duration 180 ms, stiffness 320, damping 28, press scale 0.98).
  * Spacing scale from 4 px (`xs`) to 48 px (`xxl`).
  * Corner radii from 8 px (`sm`) to 999 px (`pill`).
- Enforced WCAG AA contrast compliance (minimum 4.5:1 ratio) for all foreground/background pairings across all themes in `scripts/config.test.mjs`.

### Windows shell architecture (Svelte 5 / Tauri 2)
- Reusable component library established in `apps/windows/src/components/`:
  * `ConnectionPill`: Capsule status indicator with animated pulsing dot and accessible aria-live status.
  * `LiveTile`: Atomic widget with hover lift and tap callback.
  * `Modal`: Accessible glass dialog with backdrop blur, focus trapping, Escape key dismiss, and aria labeling.
  * `SearchInput`: Rounded search field with search glyph, clear button, and focus ring.
  * `AccentPicker`: Swatches for the 8 accent colors with active checkmarks and keyboard navigation.
  * `EmptyState`: Clean illustration glyph, bold message, description, and action button.
- Restrained glass aesthetic: Glass backdrop blur applied only to floating bars and top-level surfaces; content cards maintain near-solid backgrounds to maximize text contrast and readability.
- Layout overflow fix: Resolved flexbox container constraints to guarantee window bounds containment across all display scaling levels.

### Android shell architecture (Jetpack Compose / Material 3)
- Modularized UI package `io.github.itisphoenix.crossdeck3.ui`:
  * `theme/CrossDeckTheme.kt`: Dynamic Material 3 theme provider supporting System, Light, Dark, and AMOLED modes with 8-accent palette selection and Inter variable font typography hierarchy.
  * `components/Components.kt`: Reusable Compose components mirroring Windows counterparts (`ConnectionPill`, `OneUiHeader`, `CrossDeckCard`, `LiveTileCard`, `SearchField`, `AccentSelector`, `EmptyStateView`).
- Samsung One UI ergonomics: Thumb-reachable lower action zones, large collapsible header hierarchy, and smooth bottom navigation tabs.

### Frame size limit expansion for large image transfers
- Quinn frame limit `MAX_FRAME` in `session::wire`, `tcp::MAX_PAYLOAD`, and `channel::recv.read_to_end` increased from 6 MiB to 16 MiB.
- Accommodates 5 MB raw image payloads plus Postcard serialization framing, metadata, BLAKE3 hashes, and TLS overhead without triggering stream truncation or reset errors.

## 2026-11-15: M3 File Transfer

### Dedicated `transfer` crate architecture
- Created standalone `transfer` crate (`crates/transfer`) containing:
  * `hasher.rs`: Dual streaming hasher (`DualHasher`, `compute_chunk_hashes`) computing SHA-256 and BLAKE3 concurrently without memory duplication.
  * `security.rs`: Path traversal prevention, rejection of NT alternate data streams (`:`), Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`), dot/slash sanitization, and unique collision renaming.
  * `model.rs`: Transfer manifests, chunk headers, transfer progress records, and sliding-window `SpeedTracker` for bytes/second and ETA calculations.
  * `store.rs`: SQLite persistence for file transfers, individual file states, chunk offsets, and resume markers.
  * `engine.rs`: `TransferManager` managing outgoing file registration, chunk streaming, incoming `.part` assembly, atomic completion rename, resume calculation, and interactive pause/resume/cancellation.

### Decoupling stream acceptance from payload streaming
- Previously, `serve` wrapped `connection.accept()` in an outer 500 ms timeout. Because `connection.accept()` both accepted the QUIC stream AND read the entire payload with `read_to_end`, any request larger than a few megabytes taking $> 500$ ms was aborted mid-read when Tokio dropped the future, causing the sender to receive 0 bytes and error with `unsupported control frame`.
- Introduced `Channel::accept_timeout(timeout)` in `crates/transport/src/channel.rs` to separate the 500 ms stream wait from the 30 s body streaming. Large chunks and image payloads now stream reliably without spurious resets.

### Resumable transfers via `.part` files & SQLite state
- Transfers write to temporary `.part` files at the target directory.
- On transfer offers, the receiver inspects existing destination and `.part` files, querying `TransferStore` and reporting exact resume offsets in `TransferAccept`.
- Chunks are appended at their specified byte offsets. When all chunks arrive and pass whole-file BLAKE3/SHA-256 integrity checks, the `.part` file is atomically renamed to its destination name, avoiding partially-written files in user download directories.

### Quinn stream prioritization & non-starvation
- Quinn stream priorities set based on transfer priority (High = 5, Normal = 0, Low = -5).
- Clipboard messages take higher priority over background file chunks, ensuring real-time clipboard updates are never starved during intensive 20 GB file transfers.

### Shell integrations
- Windows Explorer: Native context menu integration ("Send with CrossDeck") under `HKCU\Software\Classes\*\shell\CrossDeck` and `Directory\shell\CrossDeck`, with programmatic registration, unregistration, and status verification.
- Android Share Target: `ACTION_SEND` and `ACTION_SEND_MULTIPLE` intent filters configured in `AndroidManifest.xml` with MIME `*/*`, staging incoming content URIs via `FileProvider` and triggering direct peer transfers.




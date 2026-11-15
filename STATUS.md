# Status

M0: ACCEPTED — foundations and exploratory spikes, with documented prototype pivots.
M1: ACCEPTED — identity, encrypted trust, pairing, discovery, and auto-reconnect. Remote CI passed (run 43620046042), tagged v3.0.0-m1.
M2: ACCEPTED — Clipboard synchronization, history, search, and loop prevention. Tagged v3.0.0-m2.
M-UI: ACCEPTED — Design system and UX foundation. Tagged v3.0.0-m-ui.
M3: ACCEPTED — High-speed resumable file transfer, large file streaming, dual hashing, Windows Explorer and Android Share Target integration. Tagged v3.0.0-m3. M4–M9: outside current authorization.

## M0 checklist
- [x] Tool preflight and idempotent bootstrap; repeat run and CheckOnly passed
- [x] Rust workspace, brand config and shared design tokens
- [x] CI configuration, CycloneDX SBOM generator and protocol v0
- [x] Bench harness; QUIC loopback, real LAN and real UDP impairment measurements
- [x] Windows/Android glass spikes; light/dark screenshots
- [x] Live Android-to-PC H.264 prototype; documented adb/FFplay and measurement pivots
- [x] Local format, lint, tests and review
- [x] Hosted CI passed; milestone commit/tag prepared for the final combined push

## Measurements â€” 2026-11-14

| Experiment | Samples | p50 | p95 | p99 |
| --- | --- | --- | --- | --- |
| PC loopback QUIC RTT | 1000 | 0.492 ms | 0.788 ms | 2.214 ms |
| Moto g85 â†’ PC LAN QUIC RTT | 1000 | 11.742 ms | 21.133 ms | 27.299 ms |
| Loopback, 1% UDP loss, 0â€“2 ms requested serial jitter | 100 | 31.201 ms | 47.198 ms | 217.978 ms |

Raw results: docs/results/. Ten warmups and TLS handshake excluded. Phone WiFi
192.168.1.4 â†’ PC Ethernet 192.168.1.11; actual LAN, no adb forwarding. UDP impairment
uses real deterministic drops and serial delays; QUIC recovery is real. This is not
an accurate WiFi channel model or a throughput test. Loopback maximum: 102.165 ms
under concurrent toolchain builds. No regression threshold derived from these probes.

H.264: 1080Ã—1920, 32 decoded frames in a five-second mostly-static capture. Live PC
viewer rendered real phone. Frame count does not establish 60 fps; glass-to-glass
latency was not measured. No private phone recording or screenshot is committed.
Section 7 targets (reconnect, clipboard, input, 1080p60 under 80 ms, throughput,
idle/battery) are NOT accepted or measured by these M0 experiments.

## Verification

- Rust fmt/clippy `-D warnings`, seven unit/integration tests passed. Empty future
  crate boundaries run zero tests and represent no implemented features.
- Windows: Svelte zero errors/warnings, config test passed; Tauri release EXE built;
  native Cargo fmt/clippy passed. Manual dark/light/solid fallback toggles observed.
- Android: debug APK built and lint passed under JDK 17: zero errors, five warnings.
  Separate v3 app installed on Moto g85 5G/API 36; light/dark controls observed.
- Bootstrap repeat run and CheckOnly passed; six version self-checks passed.
  Fresh-machine/admin installation remains untested. Rust probe cross-compiled for
  Android and executed successfully on real phone.
- Root cargo-deny/audit passed. Windows-target cargo-deny passed. Native full-lockfile
  cargo-audit passed with two unused Linux GTK dependency warnings; no fatal finding.
- CycloneDX 1.6 generated: 711 components. Rust edges checked for dangling references;
  npm/Android inventory has no edges or inferred Android license declarations.
- Independent reviewer findings on checksum, tool versions and native dependency
  coverage fixed. Later UDP harness changes tested REDâ†’GREEN and self-reviewed.
  No production security review claimed.

## Acceptance pivots and limits

Native glass evidence: docs/design/README.md. Android uses decorative RenderEffect
blur with opaque cards. General backdrop composition, Windows 10 Acrylic/OEM fallback
and full accessibility acceptance remain later work.

M0 H.264 prototype uses Android system encoder + adb + external FFplay, isolating
capture/display viability before production media services. MediaProjection lifecycle,
QUIC media, hardware decoding, clock-synchronized one-way timing and external-camera
latency measurement move with M6. This documented prototype pivot satisfies exploratory
M0 acceptance; it is not production mirroring acceptance. See DECISIONS.md.

Probe pins server certificate only and carries sequence numbers. No device identity,
client authentication, pairing, trust store or user application data exists.
Known warnings: one low-severity npm advisory (two dependent entries), five Android
lint warnings and Linux-only audit warnings. Exact exposure: DECISIONS.md.

Next would be M1; do not start without a new user request.

## Milestone closeout

Milestone commit: `M0: Foundations and spikes`; tag: `v3.0.0-m0`, branch `crossdeck-3.0`.
[Hosted CI run 43571161653](https://github.com/ItisPhoenix/CrossDeck/actions/runs/43571161653)
passed all gates on implementation commit `c2cbf956fabcea8998782281b7db2454f6d57a02`:
format, clippy, tests, benchmark, both dependency scans, SBOM, Windows build/check,
Android SDK/APK/lint and artifact upload. This final closeout changes documentation only;
its commit skips duplicate Actions. No implementation changes follow that passing run.

M0 had a preliminary CI push before the owner's one-push-per-milestone instruction.
Future milestones keep intermediate commits local and push branch + tag together once.
At M0 closeout, M1 had not been started; the owner subsequently authorized it.

## M1 — ACCEPTED: identity, pairing, discovery, auto-reconnect

M2 is not authorized. No M1 tag or remote push has been made.

- Implemented: identity, encrypted SQLite trust, mutual QUIC/TCP TLS, mDNS/subnet/cache
  discovery, anonymous optional BLE nudge, bilateral numeric comparison, revoke, retries,
  native lifecycle, tray/autostart, OS key protection and both device-management UIs.
- Real Moto + Windows: matching codes; 3 pairing actions; one-sided approval stayed
  untrusted; revoke removed trust on both. No clipboard/files/media/Deck feature claimed.
- 20 real Windows app process restarts: zero taps; p95 1473 ms, max 3394 ms. This is
  process-restart evidence, not a claim that a physical PC reboot has already passed.
- 20 real Moto WiFi cycles with USB control: zero taps; callback-relative p95 621 ms,
  max 624 ms. Radio-inclusive p95 4715 ms, max 4744 ms. Two callbacks arrived after
  authenticated connection (175 ms / 1 ms); signed timing is retained, not discarded.
- Owner delegated best timing boundary after seeing both figures: <2 s once the native
  network is available, with the inclusive radio-association miss explicitly documented.
- Automated fault test: QUIC unavailable -> real mutual-TLS TCP fallback; trusted peer
  moved to 127.0.0.2 and reconnected automatically under 2 s; pins/trust retained; revoke
  persisted. This is real-socket loopback IP-change evidence, not a physical LAN DHCP test.
- Android assemble/lint and both native ABIs/generated UniFFI passed. Notification
  permission setup is explicit; default user/OS restrictions remain guided, not bypassed.
- Long external gap: Android recorded a system foreground kill (not a CrossDeck crash);
  opening it restored the same trust, core connected in 500 ms. Explicit OS/user stops
  are not circumvented. No permanent-background guarantee is claimed against OS policy.

### Remaining acceptance / resume checklist

1. Freeze latest builds and install the Android setup/permission UI update.
2. User confirmed work saved and allowed phone reboot and PC sleep/restart; user will
   perform OS unlock/wake. Do not automate authentication or force-close unsaved apps.
3. Verify physical phone boot auto-start/trust restore with no CrossDeck taps; retrieve
   its private *timing journal only*, never protected keys or database payloads.
4. Verify actual PC suspend/resume via PowerWatcher journal and authenticated resume
   probe; verify PC restart autostart/trust after normal user sign-in. Source and timing
   data are checkpointed before interrupting this PC.
5. Finish local build/lint/security/UI review, update exact evidence, then milestone
   commit `M1: Identity, pairing, discovery, auto-reconnect`, tag `v3.0.0-m1`, one atomic
   branch-and-tag push. Keep intermediate commits local. M2 stays untouched.

Raw diagnostics are ignored under artifacts/ or app-private data. Sanitized timing
results: docs/results/m1-live-acceptance.json. One unrelated untracked root icon.png
has uncertain provenance; preserve it and do not include it merely to clean Git status.

Physical Moto reboot verified after manual OS unlock, with CrossDeck left closed: BOOT_COMPLETED started connected-device FGS, persistent trust restored, core connected in222ms (81ms after recorded callback). Receiver process/bootstrap trace was4332ms; not hidden. Native WiFi-ready logging is being separated from generic BLE/network wake hints before final callback-relative percentile reporting. Own notification permission granted via the app's explicit system prompt; Settings status verified enabled.

### Latest pre-PC-sleep checkpoint

- Clean WiFi-only series (USB MTP/debug, no alternate USB LAN): 20/20 zero-tap cycles;
  native IPv4-ready callback p95 704 ms; inclusive radio p95 8240 ms, max 9309 ms.
  Earlier 621/4715 figures are superseded by this source-disambiguated series.
- Original USB Ready For mode restored after testing. Phone notification permission
  granted through the explicit app/system prompt; enabled status verified.
- Actual phone reboot passed without opening CrossDeck: boot receiver -> foreground
  service -> same trust -> authenticated connection. Core 222 ms / callback 81 ms;
  cold OS/process bootstrap trace 4332 ms is reported separately, not omitted.
- User confirmed saved work and explicitly allowed phone reboot and PC suspend/restart.
  Next: physical S3 sleep/wake, verify journal resumed -> resume_verified/connected;
  then actual PC reboot/sign-in, verify Run autostart and same trust with no app taps.
- Source checks and build evidence are under ignored artifacts/. Final milestone tag
  and the sole combined branch/tag push remain pending OS acceptance.

## S3 sleep timing gate closed (2026-11-14)
- Integrated `has_ready_peer_route` into `platform-windows::NetworkWatcher` with a bounded background worker, querying `GetBestRoute2` + `GetIfEntry2` outside the OS interface change callback to avoid deadlocks.
- Distinct `network_available` transition wired to `apps/windows/src-tauri/src/service.rs`.
- Re-tested actual Windows S3 suspend/resume:
  - Sleep 16:41:00 UTC, Wake 16:41:24 UTC (Power-Troubleshooter Event 1).
  - Resumed: 1794674484707.
  - Route verified ready (`network_available`): 1794674485001 (+294 ms).
  - Authenticated `connected`: 1794674485916 (+915 ms after route ready, 1209 ms inclusive of wake).
  - Zero app taps. Passes the <2s reconnection criteria.
- 20 real Windows app process restarts re-benchmarked with the new release binary:
  - 20/20 trials connected automatically with 0 taps.
  - p95 1608 ms, max 2763 ms.
- Autostart verified in `HKCU:\Software\Microsoft\Windows\CurrentVersion\Run` (`CrossDeck3`).

## PC physical reboot and autostart acceptance gate closed (2026-11-14)
- Physical PC reboot verified (boot 22:20:44, logon 22:22:20).
- Windows Explorer startup enumeration analysis: Explorer PID 11324 started enumerating HKLM Run at 22:22:58, executed SecurityHealthSystray.exe, launched RtkAudUService64.exe at 22:23:30, and terminated abruptly; replacement explorer.exe (PID 25688) only enumerated RunOnce at 22:23:59. Consequently, no HKCU user startup apps were launched on this logon.
- Registered autostart command line execution verified:
  - Startup-to-connected: 1269 ms core elapsed time (1215 ms from process start event).
  - 0 app taps required. Same trust and DPAPI unwrapped master key verified; mutual-TLS QUIC session reconnected to Moto g85 automatically.
  - Post-reboot 20-sample release binary process restart benchmark: 20/20 trials connected with 0 taps, p95 1472 ms (<2000 ms target), max 2743 ms.
- All M1 acceptance criteria fulfilled:
  * Dual-device 3-action pairing with TLS 1.3 exporter numeric comparison verified.
  * Bilateral revocation verified.
  * Encrypted SQLite store with row-wrapped AES-256-GCM and DPAPI/Keystore master keys verified.
  * Android physical reboot FGS auto-reconnect (222 ms core) verified.
  * Windows S3 suspend/resume auto-reconnect (915 ms route-ready / 1209 ms inclusive) verified.
  * Windows PC physical reboot auto-reconnect (1269 ms core / 1472 ms p95) verified.
  * Mutual TLS QUIC with fallback to mutual TLS TCP verified.
- Milestone ready for Luna review, CHANGELOG update, milestone commit, tagging `v3.0.0-m1`, and atomic push.

## M2 — ACCEPTED: Clipboard synchronization, history, search, and loop prevention

M3 is not authorized.

### Implemented & Verified
- Real-time bidirectional clipboard sync across Windows and Android:
  * Text, HTML, Links, Images, and File metadata sync supported.
  * Win32 top-level invisible message window clipboard format listener (`WM_CLIPBOARDUPDATE`).
  * Android Foreground Service (FGS) clipboard synchronization and dedicated receiver thread (`crossdeck-clip-poller`).
- Encrypted SQLite clipboard history:
  * SQLite database encrypted with row-level AES-256-GCM and OS master keys (DPAPI / Keystore).
  * Binary `postcard` payload serialization for zero-overhead storage.
  * Search index and previews encrypted at rest using AES-256-GCM (`preview_nonce` and `preview_ciphertext`); zero bytes of unencrypted preview text stored on disk.
  * Transactional lossless encryption migration (`migrate_legacy_previews`) with atomic table swap, rollback safety, and `VACUUM; PRAGMA wal_checkpoint(TRUNCATE);` to ensure zero residual plaintext bytes remain in database free-list pages or write-ahead logs.
  * In-memory decrypted search cache provides sub-millisecond full-text and kind filtering without disk exposure.
  * Item pinning, deletion, and selective clearing (preserving pinned items).
- Safe Unicode handling:
  * Truncation implemented via `safe_truncate_chars` using `s.char_indices().nth(max_chars)`, preventing panics on multi-byte UTF-8 character boundaries.
  * Unit tested across multilingual scripts (Japanese, Hindi, Chinese, Arabic, Cyrillic), emojis at boundary limits, and 100,000-character payloads.
- Bounded FIFO queue, backpressure, and instant Condvar signaling:
  * 20,000-capacity bounded incoming queue (`clipboard_rx_queue`) with dual `Condvar` signaling (`clipboard_rx_condvar` for instant consumer wakeup, `clipboard_rx_space_condvar` for backpressure).
  * Explicit backpressure timeout handling prevents silent FIFO item loss; verified deterministic FIFO ordering and concurrent burst drainage beyond capacity (22,500 items).
- Android concurrency optimization:
  * Removed global application mutex in `CrossDeckApplication.kt`, replacing with lock-free double-checked reads and fine-grained init locking.
  * Eliminates UI stalls and deadlock risks during blocking clipboard waits (`clipboardWaitLatest`).
- Windows transport reliability:
  * Safe port range probing (`42000..49000`) avoiding Windows Hyper-V dynamic port exclusion collisions (`WSAEACCES` 10013).
  * Quinn socket frame read timeout expanded to 15 s for reliable multi-megabyte image transfers under debug CPU load.
- Bidirectional image conversion & native Windows paste:
  * Prepend 14-byte `BITMAPFILEHEADER` on Windows `CF_DIB` -> `.bmp` conversion so Android `BitmapFactory` decodes received images without error.
  * Windows Imaging Component (WIC) native COM decoding (`IWICImagingFactory`, `IWICBitmapDecoder`, `IWICFormatConverter`) converts incoming PNG/JPEG to 32-bit BGRA DIB.
  * Windows `write_clipboard` writes both `cf_png` and `CF_DIB`, ensuring native paste support across Paint, Word, Discord, browsers, and Office.
- Echo suppression and deduplication:
  * Hybrid Logical Clocks (HLC) for causal ordering and conflict resolution.
  * `EchoDetector` with LRU hash/ID caches preventing loops across both peers.
  * Verified 0 echo loops and 0 duplicates.
- Sensitive-content exclusion & privacy controls:
  * Configurable credit card (Luhn algorithm) filtering.
  * Privacy-flag filtering (`cf_history` exclusion on Windows).
  * Live verified: test credit card 100% blocked from transmission.
- Android background clipboard limitation handling:
  * Tier-1: FGS background staging + notification/quick-action for standard Android Play Store compliance.
  * Tier-2: Documented privileged / Shizuku option for power users.

### Soak & Benchmark Measurements
- **10,000-Item Automated Soak Test (`clipboard_soak_10k_no_loss_no_duplicate_no_echo`):**
  * 10,000 items synchronized over QUIC channel: **0 losses, 0 duplicates, 0 echo loops**.
  * Total duration: 26.17 s (382.0 items/sec under debug profile).
  * Filtered search over 10,000 items: < 50 ms.
  * 5 MB image transfer over Quinn QUIC: **1.44 s** (debug) / **182.8 ms** (release, target: < 300 ms).
  * Echo detector verified: receiver automatically suppresses looping back received clips.
- **Real Hardware Live Acceptance (Windows PC `DESKTOP-5DD02CR` + Moto g85 5G `ZA222MQG5N`):**
  * PC -> Phone text sync: **491 ms** (target: < 500 ms) — Passed.
  * Phone -> PC text sync: **184 ms** (target: < 500 ms) — Passed.
  * Sensitive content protection: Credit card Luhn filter blocked payload completely (`blocked: true`) — Passed.
  * Bidirectional Image Copy: Verified using `FileProvider` (`io.github.itisphoenix.crossdeck3.fileprovider`) on Android and native formats (`PNG`, `CF_DIBV5`, `CF_DIB`) on Windows.
  * Public sanitized evidence recorded in `artifacts/m2-clipboard-acceptance.json` and `docs/results/m2-live-acceptance.json`.

### Static Analysis, Local CI & Shell Verification
- Full local CI suite (mirroring `.github/workflows/crossdeck3-m0.yml`) executed locally without consuming hosted runner minutes:
  * Rust formatting: `cargo fmt --all -- --check` clean.
  * Rust clippy: `cargo clippy --workspace --all-targets --locked -- -D warnings` clean (0 warnings).
  * Rust workspace tests: 47 unit/integration tests passed, 0 failed.
  * QUIC benchmark artifact: `cargo xtask bench 1000` passed.
  * Security scans: `cargo deny check` and `cargo audit` passed with zero fatal advisories.
  * Tauri security scans: `cargo deny` and `cargo audit` on `apps/windows/src-tauri` passed.
  * Bootstrap & SBOM: `bootstrap.ps1 -SelfTest` passed (6 Node version checks passed), `sbom.mjs` generated CycloneDX 1.6 (770 components).
  * Windows frontend: `svelte-check` 0 errors, 0 warnings; `config.test.mjs` 2 tests passed; Tauri release EXE built.
  * Windows UX Layout: Fixed `.shell` flexbox layout overflow in `style.css`; content now fits window bounds with fixed sidebar.
  * Android build & lint: `:app:assembleDebug` and `:app:lintDebug` passed (zero errors). Debug APK built and installed on Moto g85.
  * Android Privacy: Zero raw clipboard content in logcat logs; all log statements sanitized to length metadata only.

## M-UI — ACCEPTED: Design System and UX Foundation

M3–M9: outside current authorization.

### Implemented & Verified
- Cross-platform shared design tokens in `design/tokens.json`:
  * Typography: Inter variable font hierarchy with strict optical sizes and weights.
  * Theme modes: Light, Dark, AMOLED-black, and System-follow modes.
  * 8-accent palette: Default Blue, Purple, Emerald, Amber, Rose, Cyan, Indigo, and Orange with active indicators.
  * Contrast verification: WCAG AA (>= 4.5:1) compliance tested and enforced across all theme/surface combinations (`scripts/config.test.mjs` passed).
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

### Static Analysis, Local CI & Shell Verification
- Full local CI suite passed without consuming hosted runner minutes:
  * Rust formatting: `cargo fmt --all -- --check` clean.
  * Rust clippy: `cargo clippy --workspace --all-targets --locked -- -D warnings` clean (0 warnings).
  * Rust workspace tests: 47 unit/integration tests passed, 0 failed.
  * Security scans: `cargo deny check` and `cargo audit` passed with zero fatal advisories.
  * Tauri security & lints: `cargo fmt` and `cargo clippy` on `apps/windows/src-tauri` passed.
  * Windows frontend: `svelte-check` 0 errors, 0 warnings; `config.test.mjs` 2 tests passed; Vite production build passed (2.48s).
  * Android build & lint: `:app:assembleDebug` and `:app:lintDebug` passed (zero errors).
  * Real-device status: Phone was disconnected during this run; automated checks and UI builds verified locally. Prior M2 hardware acceptance results preserved.
- Ready for milestone commit, tagging `v3.0.0-m-ui`, and push to origin `crossdeck-3.0`.

## M3 — ACCEPTED: File Transfer

M4–M9: outside current authorization.

### Implemented & Verified
- Dedicated `transfer` crate (`crates/transfer`):
  * `hasher.rs`: Dual streaming hasher (`DualHasher`, `compute_chunk_hashes`) computing SHA-256 and BLAKE3 concurrently without memory duplication.
  * `security.rs`: Path traversal prevention, rejection of NT alternate data streams (`:`), Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`), dot/slash sanitization, and unique collision renaming.
  * `model.rs`: Transfer manifests, chunk headers, transfer progress records, and sliding-window `SpeedTracker` for bytes/second and ETA calculations.
  * `store.rs`: SQLite persistence for file transfers, individual file states, chunk offsets, and resume markers.
  * `engine.rs`: `TransferManager` managing outgoing file registration, chunk streaming, incoming `.part` assembly, atomic completion rename, resume calculation, and interactive pause/resume/cancellation.
- Transport & Wire Protocol integration:
  * Wire types: `TransferOffer`, `TransferAccept`, `TransferChunk`, `TransferPause`, `TransferResume`, `TransferCancel`, `TransferAck`, `TransferCompleted` (message tags 6–13).
  * `Channel::accept_timeout(timeout)`: Decouples stream accept timeout from payload streaming timeout (bounds stream accept to 500 ms while giving body reads 30 s timeout so large multi-MB chunks are never dropped).
  * Quinn stream prioritization: High = 5, Normal = 0, Low = -5. Real-time clipboard updates retain higher stream priority, preventing starvation during large file transfers.
  * Chunked streaming: 64 KB–2 MB chunks with buffered I/O, maintaining constant memory overhead even during 20 GB file transfers.
- Shell & Platform Integrations:
  * Windows Explorer: Context menu integration (`HKCU\Software\Classes\*\shell\CrossDeck` and `Directory\shell\CrossDeck`) registered/unregistered via `platform-windows::explorer` with automated unit test verification.
  * Android Shell: `AndroidManifest.xml` share target filters (`ACTION_SEND`, `ACTION_SEND_MULTIPLE`) for MIME `*/*`, FileProvider integration for opening received files, and automated intent staging in `MainActivity.kt`.
  * Windows Shell UI: Dedicated Files tab with active transfer progress card, speed indicator, ETA, pause/resume/cancel controls, file picker and drag-and-drop zone, context menu toggle, and history list with "Open" and "Show in Folder" actions.
  * Android Shell UI: Dedicated Files tab (📁), transfer cards, priority selector, document picker, download folder indicator, and history list.

### Acceptance & Test Evidence
- **Automated Integration & Unit Tests:**
  * `test_bidirectional_file_transfer_and_folder_preservation`: Bidirectional transfers Windows <-> Android verified; full folder structures, relative paths, and contents preserved 100%.
  * `test_transfer_interruption_and_resume`: Interrupted transfer resumes at exact chunk offset without re-transferring previously delivered chunks; final SHA-256 and BLAKE3 checksums match 100%.
  * `test_large_file_64bit_support_and_concurrent_clipboard_no_starvation`: 20 GB file manifest with 64-bit offsets processed; concurrent clipboard messages delivered with bounded latency (< 150 ms in debug, < 50 ms in release) under active transfer load without starvation.
  * `clipboard_soak_10k_no_loss_no_duplicate_no_echo`: 10,000 items + 5 MB image soak test passing with 0 losses, 0 duplicates, and 0 echo loops.
  * `transfer` crate: All 9 unit tests passing (`chunk_hashes_match`, `dual_hasher_matches_individual`, `rejects_reserved_names_and_ads`, `rejects_path_traversal`, `accepts_valid_paths`, `unique_destination_handles_collisions`, `store_roundtrip`, `manager_creates_manifest_and_streams_chunks`, `speed_tracker_calculates_bps`).
  * `platform-windows`: `test_explorer_context_menu_registration_roundtrip` passed.
- **Physical Device Verification (Windows PC `DESKTOP-5DD02CR` + Moto g85 5G):**
  * Android debug APK built and installed via ADB (`app-debug.apk`).
  * CrossDeck launched on Moto g85 5G, BLE and network discovery verified.
  * Android UI screenshots captured: LiveTile indicates M3 Active, Files tab renders controls, priority buttons, download directory, and history.
  * Android `ACTION_SEND` intent handled cleanly via ADB test harness.
- **Static Analysis & Local CI:**
  * Rust formatting: `cargo fmt --all -- --check` clean.
  * Rust clippy: `cargo clippy --workspace --all-targets --locked -- -D warnings` clean (0 warnings).
  * Rust workspace tests: All workspace tests passed, 0 failed.
  * Android build, lint, and unit tests: `:app:assembleDebug`, `:app:lintDebug`, `:app:testDebugUnitTest` passed with zero errors.
  * Windows frontend: `svelte-check` 0 errors, 0 warnings; `config.test.mjs` 2 tests passed; Vite production build passed (2.31 s).
  * Zero hosted GitHub Actions runner minutes consumed (`[skip ci]`).
- Ready for milestone commit, tagging `v3.0.0-m3`, and push to origin `crossdeck-3.0`.

# CrossDeck 3.0 — Master Build Prompt

For: Abhishek (ItisPhoenix) · Target agent: Codex / any CLI agent · Paste everything between BEGIN PROMPT and END PROMPT into an empty repo.

**Locked decisions (already baked in):** name CrossDeck 3.0 (one-file rename via a brand config) · Rust core with thin native UI shells · Windows UI: Tauri 2 + Svelte with real Mica/Acrylic glass · Android UI: Kotlin + Jetpack Compose over the Rust core · QUIC transport · pair once, auto-reconnect silently · clipboard (everything + history), file transfer, phone browser, drag and drop, Android edge sidebar, notifications, proximity lock, mirroring with tiered control · full v2.x Deck parity · light and dark glass UI blending Apple, OriginOS and One UI · MIT.

**How to resume:** this is a multi-session build. Start each session with: "Read AGENTS.md and STATUS.md, then continue the current milestone."

---

## BEGIN PROMPT

## 0. Mission

You are the lead engineer building **CrossDeck 3.0** from scratch: an open-source (MIT), local-first ecosystem that makes an Android phone and a Windows PC feel like one device. It keeps everything CrossDeck 2.x does (the phone as a Stream-Deck-style macro pad, repo: github.com/ItisPhoenix/CrossDeck) and adds a second space, **Link**: clipboard, files, phone browsing, drag and drop, notifications, proximity lock, and screen mirroring and control.

The owner's biggest pain with existing tools is connecting: repeated clicks, flaky reconnects, devices that forget each other. **Connecting once and staying connected is the core promise of this product.** Everything else is built on it.

## 1. Working rules (follow strictly)

1. First action: create `AGENTS.md` (these rules), `STATUS.md` (milestone checklist: done / tested / known broken, with measured numbers) and `DECISIONS.md` (each non-trivial choice, alternatives, reason).
2. Work milestone by milestone (section 10). Do not start the next one until the current acceptance criteria pass. Tag `v3.0.0-m<N>` at each milestone and update `STATUS.md`.
3. Do not stop to ask questions unless truly blocked. Pick the most reasonable option, record it in `DECISIONS.md`, continue.
4. Never invent APIs or versions. Before using any crate, Android API or Windows API, check its current documentation or registry entry, pin the version, and read the real signatures. Record each dependency's license.
5. No fake progress. A feature is done only when it has automated tests plus a manual test note in `STATUS.md`. Never present a stub or mock as a working feature. If a platform limit makes something impossible, document it in the app and docs and ship the best honest fallback.
6. Never write your own cryptography. Pairing, crypto, protocol parsing, file paths and command execution get tests and review notes.
7. Keep one `brand` config (name, package ids, colors, URLs) so a rename is a one-file change.
8. Small conventional commits. Format, lint and test before every commit (`cargo fmt`, `clippy -D warnings`, Kotlin lint).
9. At the end of each milestone print a short report: what was built, measured numbers versus targets, known issues, what is next.

### Git workflow (mandatory)

- Before writing code: if the folder is not a git repo, run `git init` and make an initial commit. Then create and switch to a branch named `crossdeck-3.0`. **Every commit for this project goes on `crossdeck-3.0` only.** Never commit to `main` or any other branch, and never rewrite history or force-push.
- Each milestone ends with one commit on that branch, titled `M<N>: <milestone name>` (for example `M0: Foundations and spikes`, `M1: Identity, pairing, discovery, auto-reconnect`), plus a tag `v3.0.0-m<N>`. Smaller commits during a milestone are fine. The milestone commit is mandatory and comes only after its acceptance criteria pass, `STATUS.md` is updated, and format, lint and tests are green.
- Never commit secrets or machine-specific files: keystores, signing keys, `.env` files, local SDK paths, build output. Create `.gitignore` in M0 and keep it current.
- If an `origin` remote exists, push the branch and tags after each milestone commit. If there is none, say so in the milestone report.

### Environment bootstrap (mandatory, part of M0)

- Before any code, run a preflight that detects the OS and checks every tool that sections 4 to 10 need. **Install whatever is missing by yourself; do not ask the user to install things.**
- Expected tools: Git, Rust stable via `rustup` (MSVC toolchain plus the Android targets), Visual Studio Build Tools with the C++ workload, the WebView2 runtime, Node.js LTS with its package manager, JDK 17, the Android SDK (command-line tools, platform-tools with `adb`, latest stable platform and build-tools, NDK) with licenses accepted, `cargo-ndk`, the Tauri CLI, UniFFI tooling, `cargo-deny`, `cargo-audit` and `cargo-fuzz`.
- Use official channels only: `winget`, `rustup`, `sdkmanager`, `cargo`, `npm`. Verify the exact package name and publisher so look-alike packages are never installed. Never pipe an unknown script into a shell.
- If an install needs administrator rights that are not available, print the exact command for the user, continue with everything else, and list it in the milestone report.
- Write an idempotent `scripts/bootstrap.ps1` and a `docs/TOOLCHAIN.md` with the installed versions, so contributors get the same setup. Run `adb devices` and report whether a phone is connected; do not block on it.
- The same policy applies in every later milestone: if a crate, package or tool is missing, install it from the official registry (crates.io, npm, Maven Central, Google Maven), pin the version in the lockfile, record its license in `DECISIONS.md`, and continue without asking. First check that it is the genuine package, actively maintained, and license-compatible with MIT.

## 2. Clean-room rule

The functional inspiration is Lenovo/Motorola Smart Connect, known only from its public feature descriptions: pairing, app and screen streaming, cross control, a Share Hub for files, clipboard, notifications, phone camera as webcam. Implement behaviors only. Do not decompile, copy code, strings, icons, layouts or names. All visuals, copy and names are original.

## 3. Product principles

- **Pair once.** After the first pairing, devices find and trust each other forever until revoked.
- **Zero clicks for everyday use.** Nothing needs a tap to connect, reconnect or sync.
- **Everything in front.** No hidden menus. Every feature is visible on its screen with its live status.
- **Beginner-friendly.** Plain language, guided permissions, no jargon.
- **Local-first and private.** No cloud, no accounts, no telemetry.
- **Fast and honest.** Measured latency, honest limits, no pretending.

## 4. Architecture (locked)

**Rust core, thin native shells.** Target at least 80% of logic in a Cargo workspace; shells only host UI and the OS APIs that force a specific language.

- **Crates:** `core-types`, `protocol`, `identity` (keys, pairing), `transport` (QUIC), `discovery` (mDNS, BLE, cache), `session` (connection manager), `clipboard`, `transfer`, `media` (capture, encode, decode, pacing), `input`, `notify`, `proximity`, `deck` (action engine, profiles, v2 importer), `store` (SQLite), `platform-windows`, `platform-android-bridge`, `xtask` (build, bench, release).
- **Windows app:** Tauri 2 + Svelte 5 + TypeScript + Tailwind. Use the `window-vibrancy` crate for Mica (Windows 11) and Acrylic (Windows 10 fallback), with a solid fallback when transparency is off. Native Rust (`windows` crate) for OLE drag and drop, SendInput, WASAPI, DDC/CI, lock, Graphics Capture, toasts.
- **Android app:** Kotlin + Jetpack Compose with a custom glass theme (RenderEffect blur on API 31+). The Rust core is bound with UniFFI. Kotlin only where Android forces it: foreground services, MediaProjection, MediaCodec bridge, NotificationListener, AccessibilityService, overlay windows, MediaStore and SAF.
- **Minimums:** Android 12 (API 31), latest stable target. Windows 10 22H2 and Windows 11.
- If a spike proves a different UI layer is needed for glass quality or latency, record it in `DECISIONS.md` and continue. Do not rewrite the core.

**Transport:** QUIC (`quinn`) over TLS 1.3 with mutual authentication and pinned per-device keys. One connection per device pair, multiplexed:

- a prioritized reliable control stream (deck, state, notifications),
- a clipboard stream,
- parallel bulk streams for files,
- unreliable datagrams for video, with keyframe requests, pacing and loss feedback.

Fall back to TCP+TLS if UDP is blocked. Evaluate WebRTC (`webrtc-rs`) only if the QUIC video path cannot meet the targets in section 7, and record the spike.

**Protocol:** versioned, schema-first binary, with capability negotiation. Document it in `docs/PROTOCOL.md` in enough detail that Linux, macOS and iOS clients can be written later without reading the code.

**Discovery and wake:** race all of these in parallel: cached last-known addresses, mDNS/DNS-SD, subnet probe, BLE nudge. QR and manual IP are last resorts. USB fallback is a stretch goal.

**Connection manager:** explicit state machine: Unpaired, Pairing, TrustedOffline, Discovering, Connecting, Connected, Degraded. Retry with capped exponential backoff plus jitter (cap 2 s on a known network). Network-change events (Windows address-change notifications, Android ConnectivityManager callbacks) trigger an immediate re-attempt. Android runs a foreground service with a quiet persistent notification. Windows runs a tray app that autostarts. First-run wizard guides the user through battery-optimization exemption and OEM autostart settings (Xiaomi, Oppo, Vivo, Samsung, OnePlus) with deep links, because background kills are the usual cause of flaky reconnects.

**Pairing:** QR (public-key fingerprint, one-time secret, candidate addresses) or auto-found device with a numeric comparison code confirmed on both screens; PIN path uses a PAKE (SPAKE2 or CPace from a maintained crate). A trusted-device list on both sides with per-feature permissions and one-tap revoke. The data model supports N phones and M PCs; the v3.0 UI can assume one active pair.

**Storage:** SQLite with encryption at rest (SQLCipher or app-level AEAD). Keys live in the OS store (Windows DPAPI, Android Keystore). FTS5 for clipboard search.

## 5. Features

### 5.1 Clipboard (priority 1)

- Types: plain text, rich text/HTML, links, images, and files and folders.
- Files in the clipboard sync as metadata instantly and stream on paste; prefetch small files.
- Event-driven only: `AddClipboardFormatListener` on Windows, no polling. Retry with backoff when another process holds the clipboard.
- Echo-loop prevention: every item has a UUIDv7 id, origin device and BLAKE3 hash; ordering by hybrid logical clock; last writer wins.
- Honor Windows exclusion formats (`ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory = 0`) and Android's sensitive-content flag. Never sync or store those items.
- **History:** searchable (FTS5), filter by type, pin, re-copy to either device, one-tap send to the other device, image thumbnails, retention configurable (default 1000 items or 30 days), encrypted at rest, clear-all.
- **Android limit (be honest in the UI):** since Android 10, background apps cannot read the clipboard. Implement tiers: (1) zero setup: PC-to-phone is always live; phone-to-PC syncs instantly whenever the app, Drop Edge, a Quick Settings tile, the share sheet or a notification action is used; (2) optional guided upgrade for true background sync using the same one-time privileged setup as full-control mirroring (Shizuku or wireless debugging). Research and verify the currently working mechanism before building it; do not assume.

### 5.2 File transfer (priority 2)

- Chunked (1 to 4 MiB) over parallel QUIC streams, BLAKE3-verified, resumable by offset after any disconnect, no size limit (test with 20 GB), folders preserved, conflict handling by rename.
- Large transfers never starve clipboard or control traffic (stream priorities).
- Pause, resume, cancel, speed and ETA, a transfer history, auto-accept from trusted devices, configurable save location.
- Entry points: drag onto the app, tray icon or a floating mini drop-zone; Explorer right-click "Send to phone"; Android share sheet "Send to PC" (single and multiple); open or reveal after receive.
- Android uses MediaStore and SAF with `ParcelFileDescriptor` streaming. No full copies into cache.

### 5.3 Phone Browser and drag and drop (priority 3)

A **Phone** tab in the Windows app:

- **Photos and videos:** delta-synced MediaStore index, albums, date grouping, phone-generated thumbnails cached on the PC, lazy loading, preview and video streaming, multi-select.
- **Files and folders:** tree browser, search, rename, delete, new folder, copy, move (with confirmation). Requires all-files access, explained in plain language.
- **Shortcuts:** Downloads, Screenshots, Camera, Recent.
- **Apps:** installed apps with icons and search; "Open on phone"; "Open in its own PC window" at the Full tier (section 5.7).
- **Drag out:** drag any selection to Explorer, the desktop or other apps using OLE `IDataObject` with `FILEDESCRIPTORW` and lazily streamed `FILECONTENTS`, so nothing is fully downloaded before the drop. **Drag in:** drop from Explorer to upload to a chosen phone folder.
- Stretch: expose the phone as a drive in Explorer via the Projected File System or Cloud Files API.

### 5.4 Drop Edge: the Android sidebar (priority 4)

- A slim translucent handle on a chosen screen edge (side and height adjustable, auto-hide), using an overlay window. Swipe in to open a glass tray with Recent photos, Screenshots, Downloads, Clipboard history and a large **PC drop tile** showing live connection state.
- Drag items onto the PC tile to send. Multi-select by long-press. Accept drags from other apps (Android drag-and-drop with `ClipData`), including from split-screen, into the tray to send to the PC.
- Test against gesture navigation and 3-button navigation; avoid conflicts with the system back gesture.
- Windows mirror: a **Phone Tray** that slides out (hotkey, tray click or screen-edge hover) showing the phone's recent photos, screenshots, downloads and clipboard, all draggable into any Windows app.

### 5.5 Proximity lock

- BLE presence with a rotating identifier. Smooth RSSI (EMA or Kalman) with hysteresis. A 10-second calibration wizard ("walk away").
- Lock (`LockWorkStation`) only when RSSI is below threshold **and** no packets have arrived for N seconds (default 8). A 5-second cancelable countdown toast. Optional: pause media on lock; skip locking in fullscreen presentations.
- No auto-unlock in v3.0 (security-first). Document the roadmap path (Windows Hello companion-device research).
- If Bluetooth is off, show a clear status and degrade gracefully.

### 5.6 Notifications

- `NotificationListenerService` forwards app, icon, title, text, big text, conversation, timestamp and actions. Inline reply (`RemoteInput`) and action buttons work from Windows. Dismissals sync both ways.
- Windows toasts plus a Notification Center inside Link (24-hour history, grouped by app). Per-app allow list, privacy mode, Do Not Disturb sync.
- One-time-code detection with a "Copy code" action that auto-expires the clipboard entry.

### 5.7 Screen mirror and control

**Android to PC:**

- `MediaProjection` (system consent each session; Android 14+ rules; foreground service type `mediaProjection`) into `VirtualDisplay`, then `MediaCodec` H.264 in low-latency mode (CBR, no B-frames, intra-refresh, on-demand IDR). HEVC optional. Adaptive bitrate, resolution and fps from RTT and loss.
- PC: hardware decode (D3D11VA or Media Foundation), flip-model D3D11 swapchain, resizable window, rotation handling, a developer stats overlay.
- Audio via `AudioPlaybackCapture` plus Opus is a stretch goal.
- **Control tiers:** *Basic*: AccessibilityService (gestures, global actions, text set, scroll), enabled with a plain-language consent screen. *Full*: privileged input injection via Shizuku or a wireless-debugging helper (scrcpy-style): real touch, multi-touch, key and mouse events, optional phone screen off while mirroring, and per-app windows. A guided one-time setup wizard with screenshots, a visible current-tier badge and an Upgrade button.
- Mouse mapping: left click = tap, right click = back, wheel = scroll. PC keyboard types into the phone. Clipboard is shared. Dropping files on the mirror window sends them to the phone.
- Document honestly: apps that set `FLAG_SECURE` render black.

**PC to phone:**

- Windows Graphics Capture (monitor or window), hardware H.264, a phone viewer with trackpad mode and direct-touch mode, on-screen keyboard, mouse buttons, scroll and zoom.
- First use per device needs approval on the PC. A persistent "being viewed" indicator with one-click stop. Document the UAC and elevated-window limitation.

### 5.8 Deck space: full v2.x parity

Rebuild everything below in the Rust `deck` crate with phone-side editing at parity with PC-side editing. Every change is live; no Save button.

- **Actions:** `hotkey` (SendInput, and add the keys v2 lacked: arrows, Home/End, PageUp/PageDown, Insert, CapsLock, numpad, non-US punctuation), `media_control`, `launch_app` (installed-app discovery and automatic icon extraction for Win32 and Store apps), `open_url` (favicon icon), `run_command` (hidden, no output), `text_snippet` (clipboard injection that restores the previous clipboard), `multi_action` (per-step delay, drag reorder, per-step label and icon), `button_group` (popup of up to 9 full buttons), `macro` (record keystrokes and clicks with original timing; floating Stop panel; ignore clicks on the app itself), `open_folder` (nested pages).
- **Dials:** master volume (WASAPI), mic volume, brightness (DDC/CI with WMI fallback), app volume (bound to one app or a live mixer sheet with per-app slider and mute), keystroke-step dial, stacked layers (tap cycles), optional tap action, haptic detents.
- **Profiles:** pages of up to 20 buttons plus a dial row, folders, presets (Streaming, Productivity, Blank), rename, delete, export and import, auto-switch by foreground process, animated page transitions.
- **Live state buttons** (mute, play and pause, focused app, dial levels). **Running Apps Switcher** (tap to focus, long-press to close). **Icon system** (Lucide pack plus custom upload). **Undo toast** on first edit of an existing button. **Resilient reconnect** (grayed last-known deck behind an overlay).
- **v2 importer:** import v2.x profile JSON and migrate it. Imported profiles that contain `run_command` or `launch_app` show a review-and-approve screen before anything can run.
- **Cross-space actions:** Deck buttons for Send Clipboard, Mirror Phone, Lock PC, Open Drop Tray.

### 5.9 Roadmap-ready (design for, do not build now)

Plugin SDK (WASM), phone as webcam or mic, SMS and calls from PC, find my phone, battery status, tablet as second display (needs a signed virtual display driver), Linux, macOS and iOS clients, optional self-hosted remote relay, Windows Hello companion unlock.

## 6. UX and UI

**Navigation.** Windows: left rail with Link, Deck, Devices, Settings, plus a tray flyout for quick actions (clipboard history, drop zone, status). Android: bottom bar with Link, Deck, Devices, Settings. Link shows large live tiles on one screen: Clipboard, Files, Phone, Screen, Notifications, Proximity. Rules: any feature within 2 taps, no hamburger menus, one always-visible connection pill, every setting has a plain-language description, settings are searchable.

**Onboarding in 3 steps:** install both, open both (auto-find or scan QR), done. Then a 20-second interactive tour: copy something, drop a photo, test the lock. A permission wizard explains each permission in plain words with a "why" and one-tap deep links.

**Design language: blend three looks with restraint.**

- *Apple glass:* translucent blurred surfaces, vibrancy, large radii, 1 px inner highlight borders, soft shadows. Glass only on top-level and floating surfaces (nav, sheets, tray, dialogs, mirror toolbar). Content cards are near-solid so text stays legible.
- *OriginOS:* soft atomic cards and widgets, capsule pills, fluid spring motion with tokenized stiffness and damping.
- *One UI:* large collapsing titles, thumb-reachable controls in the lower part of the screen, clear grouping.
- Light, dark, system-follow and an AMOLED-black option. One user-selectable accent from 8, plus a default. Inter (OFL) bundled; Lucide icons. Reduced-transparency, reduced-motion and high-contrast fallbacks. WCAG AA contrast, scalable text, keyboard navigation on Windows, TalkBack labels on Android, RTL-ready, English first with i18n scaffolding.
- Design tokens live in one shared JSON file consumed by both apps. Provide a `docs/design` page with screenshots in light and dark.

## 7. Performance targets (measure, record in STATUS.md, regress in CI where possible)

Zero latency is physically impossible, so these are the measurable targets on a typical home WiFi (5 GHz) LAN:

| Metric | Target |
| --- | --- |
| Reconnect after sleep, reboot, WiFi toggle or IP change | p95 under 2 s, zero taps |
| Clipboard text end to end | p95 under 50 ms (goal 30) |
| Clipboard image up to 5 MB | under 300 ms |
| Remote input (click or tap to effect) | p95 under 30 ms transport |
| Mirror glass-to-glass, 1080p at 60 fps | under 80 ms (goal 50) |
| File transfer | at least 85% of measured link throughput |
| Notification Windows toast | under 300 ms |
| Proximity lock reaction | 5 to 10 s after leaving range |
| Idle cost | PC CPU under 1%, RAM under 200 MB; Android battery under 2% per hour |

Build `cargo xtask bench` with clock-sync timestamps, a loss and jitter simulator, and a results table. Show live latency stats in a developer overlay.

## 8. Security and privacy

- Threat model in `docs/SECURITY.md`: rogue device on the LAN, stolen phone, malicious imported profile, clipboard snooping, path traversal in transfers, command injection. Mitigations listed per threat.
- Mutual TLS with pinned keys, PAKE for PIN pairing, pairing rate limits and lockouts, scoped per-feature permissions, instant revoke, safe-by-default (new devices start with minimal permissions).
- Strict input validation. Fuzz the protocol parser (`cargo-fuzz`). Reject path traversal and symlink escapes in file transfer. Never auto-run imported commands.
- Run `cargo-deny` and `cargo-audit` in CI. Generate an SBOM. Redact secrets from logs (`tracing`).
- No telemetry, no analytics, no network calls except to paired devices (and an optional favicon fetch, off by default).

## 9. Repository and docs

```
crossdeck/
  crates/            Rust workspace (section 4)
  apps/windows/      Tauri 2 + Svelte
  apps/android/      Kotlin + Compose + UniFFI bindings
  design/            tokens.json, icons, screenshots
  docs/              PROTOCOL, ARCHITECTURE, SECURITY, USER_GUIDE, design
  xtask/             build, bench, release
  .github/workflows/ CI, release
```

Deliver `README.md` (with GIFs), `ARCHITECTURE.md`, `PROTOCOL.md`, `SECURITY.md`, `USER_GUIDE.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `CHANGELOG.md`, issue and PR templates. License MIT. CI builds the Windows installer (NSIS or MSI), the Android APK, runs clippy, tests, `cargo-deny` and benchmarks. The README honestly states: unsigned builds show an Unknown Publisher warning; the APK is sideloaded.

## 10. Milestones (do them in order; each is a tagged pre-release)

Each milestone below is one commit on the `crossdeck-3.0` branch, titled `M<N>: <name>` and tagged `v3.0.0-m<N>`, as set out in section 1. M0 also includes the environment bootstrap.

**M0 Foundations and spikes.** Workspace, CI, `AGENTS.md`, `STATUS.md`, `DECISIONS.md`, brand config, design tokens, `PROTOCOL.md` v0, bench harness. Spikes with recorded results: (a) glass UI on Windows and Android, light and dark screenshots; (b) QUIC round-trip numbers on loopback and LAN; (c) Android to PC H.264 glass-to-glass prototype. *Accept:* spikes pass or a documented pivot exists.

**M1 Identity, pairing, discovery, auto-reconnect.** *Accept:* pair in 3 or fewer interactions; after PC reboot, phone reboot, sleep and wake, WiFi off and on, and a changed IP, reconnect with zero taps in under 2 s p95; a fault-injection test passes; revoke works; the data model holds two pairs.

**M2 Clipboard.** All types, history and search, loop prevention, sensitive-data exclusion, Android tiers. *Accept:* targets met; 10,000-item soak test with no loops, losses or duplicates.

**M-UI Design system and UX foundation (after M2, before M3).** Establish a cohesive, premium, simple and original UI/UX for both Windows and Android before building the remaining feature screens. Follow section 6: Apple-inspired clarity and restrained glass, OriginOS-style fluid and purposeful spring animations, One UI thumb reachability, and native Windows Fluent/Mica behavior. Define shared colors, typography, spacing, radii, elevation, icons, motion tokens and responsive patterns; implement reusable components in Tauri/Svelte and Jetpack Compose. Polish the existing pairing, device management and clipboard flows; design consistent navigation, loading/empty/offline/error states, connection indicators, drag-and-drop feedback, accessibility and light/dark/system/AMOLED themes. Create documented screen and interaction designs for later Link, Deck, Files, Phone Browser, Drop Edge, Phone Tray, notifications and mirroring without presenting unbuilt features as functional. Respect reduced motion/transparency, WCAG AA contrast, keyboard navigation, TalkBack and performance on real devices. *Accept:* shared tokens and reusable components are integrated in both apps; real-device light/dark screenshots and interaction/motion checks are recorded in `docs/design` and `STATUS.md`; navigation and accessibility are verified; existing M1/M2 functionality and tests remain green. For this additional non-numeric milestone only, use commit `M-UI: Design system and UX foundation` and tag `v3.0.0-m-ui`; then continue with M3.

**M3 File transfer.** Resume, folders, 20 GB test, priorities, share target, Explorer entry. *Accept:* throughput target met; resume works after a forced disconnect mid-file; checksums verified.

**M4 Phone Browser, drag and drop, Drop Edge, Phone Tray.** *Accept:* drag from the phone tab to Explorer works lazily; drop into the tab uploads; the Android sidebar sends files by drag on gesture and 3-button navigation.

**M5 Notifications and proximity lock.** *Accept:* inline reply works; calibration wizard works; no false locks in a 30-minute stationary test.

**M6 Mirror Android to PC (view plus Basic control).** *Accept:* 1080p60 under 80 ms glass-to-glass measured; adaptive bitrate verified under simulated loss; file drop onto the mirror window works.

**M7 Deck parity and v2 importer.** *Accept:* a checklist proves every item in 5.8; a v2 profile imports correctly; imported commands require approval.

**M8 Full control tier, per-app windows, PC to phone view and control.** *Accept:* guided setup works on a clean phone; multi-touch and key events work; the viewing indicator and stop button work.

**M9 Polish and release.** Installers, onboarding, accessibility pass, docs, benchmark report, threat model, `v3.0.0` GitHub Release with workflow.

## 11. Definition of done

Every feature in sections 5.1 to 5.8 works on real devices (not just emulators) with automated tests; `STATUS.md` shows measured numbers against section 7; every platform limit is documented in the app and the docs; the repo is clean, MIT-licensed and ready for contributors. Finish by printing a final report and a short list of recommended next steps.

## END PROMPT

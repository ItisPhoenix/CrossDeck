# CrossDeck 3.0 — M1 handoff

Updated 2026-11-14, Asia/Calcutta. Owner chose a handoff instead of rushing the remaining acceptance gates.

## Start here

Workspace: `D:\CrossDeck\Crossdeck 3.0`; Git root: `D:\CrossDeck`.
Branch: `crossdeck-3.0`. M1 implementation checkpoint: `bca8d6c`.
Remote branch still ends at M0 (`5522fae`). **M1 has not been tagged or pushed.**
Read AGENTS.md, STATUS.md, DECISIONS.md, the master build prompt and
`docs/superpowers/plans/2026-11-14-m1.md` before changing code.

Owner instructions:
- Finish M1 only; do not start M2 or alter parent v2 code.
- All future subagents must use `gpt-6-luna` (use fork_turns=none with a self-contained brief).
- Keep intermediate commits local. Exactly one final combined branch-and-tag push per milestone.
- No force push/history rewriting, no secrets/local SDK paths/build outputs in Git.
- Be terse; preserve validation, security, accessibility and honest hardware evidence.

## What is implemented

Shared Rust identity, certificate fingerprints, pinned mutual TLS 1.3 QUIC, real TCP/TLS
fallback, encrypted SQLite identity/trust, DPAPI/Keystore master-key wrapping, Android
AtomicFile key durability, two-screen TLS-exporter numeric comparison, minimal initial
permissions, revoke, bounded/rate-limited pairing, cached/mDNS/subnet discovery, anonymous
optional BLE nudge, automatic retries, real UniFFI Kotlin/JNA bridge, Windows tray/startup/
singleton/network/power integration, Android foreground/boot/network lifecycle, and both
native device-management UIs. Inter/Lucide/shared tokens are used. No M2 feature is built.

Key files:
- `crates/session/src/engine.rs`, `wire.rs`, `journal.rs`
- `crates/transport/src/tls.rs`, `tcp.rs`, `channel.rs`
- `crates/identity`, `crates/store`, `crates/discovery`
- `crates/platform-windows/src/{network,power,autostart,instance,ble}.rs`
- `crates/platform-android-bridge` (actual UniFFI object/metadata)
- `apps/windows/src-tauri/src/{main,service}.rs`, `apps/windows/src/App.svelte`
- Android `MainActivity`, `CrossDeckApplication`, `ConnectionService`, `BootReceiver`
- `scripts/android-bridge.ps1`, `bench-m1-startup.ps1`, `bench-m1-wifi.ps1`,
  `check-android-ui.ps1`, `test-m1-suspend.ps1`

## Verified evidence — do not redo or mislabel it

Real hardware: Windows desktop + Moto g85 5G, Android API36. Final network-control tests
used USB ADB serial `ZA222MQG5N`; re-inventory before use because transport ids change.

1. Live pairing: exactly three pairing actions (PC Pair, phone Codes match, PC Confirm).
   Codes matched; one-sided confirmation remained untrusted. No mock state used.
2. Live revoke: phone and PC both removed trust; re-pairing worked.
3. Twenty real Windows **app process** restarts: zero app taps; launch-to-authenticated
   p95 **1473 ms**, max **3394 ms**. This is NOT a physical PC reboot test.
4. Twenty clean real WiFi cycles: native WiFi/Ethernet IPv4-ready event to authenticated
   connection p95 **704 ms**, max811ms. Radio-inclusive p95 **8240 ms**, max9309ms.
   All twenty reconnected with zero taps. Earlier generic-callback 621/4715 figures are
   superseded. BLE hints are logged as `network_changed`; actual availability uses the
   distinct `network_available` event. Do not conflate them.
5. Owner was shown the timing miss and said **"choose best"**: use <2s once the native
   network is available, while retaining the inclusive OS radio delay explicitly in the
   app/docs/report. It is not a literal <2s WiFi-button-to-connected pass.
6. Real phone reboot: boot id changed; after manual OS unlock, BOOT_COMPLETED started
   connected-device FGS and restored the same trust WITHOUT opening CrossDeck. Core
   startup-to-connected **222 ms**, recorded callback-to-connected81ms. Cold OS/process
   bootstrap trace4332ms is retained separately. Initial check was simply too early for
   delayed boot-broadcast delivery; it was not a receiver failure.
7. Real PC S3 sleep/wake occurred: Windows Power-Troubleshooter event1 confirms it.
   Sleep UTC15:29:58.8873996, wake15:30:38.6628120. Native journal resumed timestamp
   1794670238655, authenticated connected1794670242926: **4271 ms inclusive**,
   zero app taps. **Do not call this an under-2s wake pass yet.** Network restoration
   versus application delay has not been separated accurately.
8. Automated actual-socket tests: QUIC unavailable -> mutual-TLS TCP fallback; TCP-first
   pairing saves listening ports rather than temporary source ports; trusted automatic
   reconnection to changed IPv4 loopback address127.0.0.2 under2s; persistent revoke,
   two-peer store model, wrong keys/tamper rejection, attempt lockout, protocol vectors,
   bounded parser, resume ACK probe, journal cap/error cases. Tests pass.
9. Notification setup was exercised through the actual Android permission prompt:
   own POST_NOTIFICATIONS is granted; Settings showed enabled. Optional BLE was active.

Public sanitized data: `docs/results/m1-live-acceptance.json`.
Private ignored evidence: `artifacts/m1-live-acceptance.json`, `m1-pc-process-restart.json`,
`m1-wifi-reconnect.json`, `m1-wifi-samples.jsonl`, `m1-phone-boot-test.json`,
`m1-phone-postboot-events.jsonl`, `m1-pc-suspend-test.json`, `m1-system-resume.xml`.
Never share keys or databases. Journals contain only fixed events, timestamps and pid.

## Current test/setup state

- Original phone USB **Ready For** mode is restored. It creates an extra RNDIS IP network.
  That network can recover CrossDeck before WiFi returns, which caused an earlier test
  driver's false timeout. For clean WiFi-only tests, mode was temporarily `mtp`, route
  output verified no RNDIS interface, and then original `readyfor` was restored.
- `svc usb getFunctions` writes its answer to stderr; capture `2>&1` if reading it.
  The original restore command was verified accepted before changing mode.
- A self-restoring USB helper was used; its own process was stopped after explicit
  restoration. No reboot is scheduled. The actual PC reboot has NOT happened.
- Apps are installed; Windows is running in the tray/background, phone FGS should be
  running. Check current processes/connection rather than assuming historical state.
- A long external gap earlier produced an Android system foreground kill, not a recorded
  CrossDeck crash. Opening restored trust. OS/user stops are respected; do not defeat them.
- One unrelated untracked workspace-root `icon.png` has uncertain provenance. It matches
  the existing original icon, but no agent established ownership. Preserve it; do not stage
  or delete merely to obtain a clean status.
- All active implementation agents were stopped for this handoff. No route-readiness
  helper was integrated. Check Git status before accepting any late file changes.

## Exact remaining work

### 1. Close the PC sleep timing gate

The inclusive4271ms result is real. Determine how much is NIC/link restoration and how
much is app retry delay. The last generic network notification preceded auth by901ms,
but generic notifications include BLE/interface churn: **that is not reliable proof of
network readiness.** Do not simply relabel the wake result as a pass.

A prepared read-only Windows helper now exists in `crates/platform-windows/src/route.rs`, exported as `has_ready_peer_route(&[SocketAddr]) -> bool`. Package tests/clippy passed after a small syntax correction, but it is NOT integrated into the network event worker:
`GetBestRoute2` to known peer IPv4 addresses + `GetIfEntry2`, require OperStatusUp and
MediaConnectStateConnected. If implemented, query outside NotifyIpInterfaceChange's
callback on a bounded background worker (callbacks can deadlock if doing route queries
inline). Record a distinct `network_available` transition, then repeat actual S3 once.
Power callback already logs `resumed` and probes trusted channels (500ms bound), logging
`resume_verified` after an ACK or reconnecting if stale.

### 2. Actual PC reboot/autostart

Owner explicitly confirmed work saved and allowed phone reboot plus PC sleep/restart,
with manual wake/unlock. Notify before disruption; never force-close unsaved apps or
attempt OS authentication. If the handoff is much later, check current readiness.
Use normal restart (no force flag). Source is checkpointed. Verify after normal sign-in:
Run autostart starts the existing development EXE in background, same trust remains,
and connection restores with no CrossDeck taps. Read the journal before manually
launching the app; manually opening it would invalidate an autostart claim.

### 3. Final checks/review/report, then the one push

Source builds/tests/lint/security scans were green at the checkpoint. Recheck after any
change. Android lint has one advisory (newer Gradle9.9.1 offered vs pinned9.4.1).
Root/native Cargo scans passed; full native lock audit may warn about unused Linux GTK
packages. npm has the documented low-severity deepmerge build-tool advisory (no fix).
No production security certification/fuzz campaign is claimed.

Finish an independent Luna review, update STATUS/DECISIONS/CHANGELOG and public evidence.
Final commit title: `M1: Identity, pairing, discovery, auto-reconnect`.
Tag `v3.0.0-m1` only after acceptance. Then **one** command:

```powershell
git push --atomic origin crossdeck-3.0 v3.0.0-m1
```

Watch that milestone CI and report its real status. Do not create intermediate pushes
or mark M2 started. The workflow was updated with NDK/UniFFI/cargo-ndk bridge tooling.

## Useful commands / locations

```powershell
# from D:\CrossDeck\Crossdeck 3.0
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny check
cargo audit
# native host is a separate Cargo workspace/lockfile: scan it too
cargo deny --manifest-path apps/windows/src-tauri/Cargo.toml --config deny.toml --target x86_64-pc-windows-msvc check
cargo audit --file apps/windows/src-tauri/Cargo.lock
pwsh -File scripts/bench-m1-wifi.ps1 -SelfTest
# Windows: cd apps/windows; npm run check; npm test; npm run tauri build -- --no-bundle
# Android: set JAVA_HOME/ANDROID_HOME process-locally, then gradlew.bat assembleDebug lintDebug
```

Windows journal: `%LOCALAPPDATA%\io.github.itisphoenix.crossdeck3\session-events.jsonl`.
Phone journal (debug APK only):
`adb -s ZA222MQG5N shell run-as io.github.itisphoenix.crossdeck3 cat files/session-events.jsonl`.
Never read protected-key files or database payloads for timing work.

PowerShell7 may deserialize ISO JSON dates to DateTime automatically. For suspend
metadata use `[DateTimeOffset]$request.requested_at_utc`, not Parse(stringified local date).

Computer plugin updated during the session. Active skill was
`C:\Users\abhi2\.codex\plugins\cache\openai-bundled\computer-use\26.1111.21308\skills\computer-use\SKILL.md`.
Read current skill/docs; locate newer version if stale. Use node_repl + `@oai/sky` for
Windows GUI, select exactly one returned window, observe then one action then refresh.
Physical Escape previously stopped control; user explicitly resumed it afterward.
Do not automate password/login or security dialogs. Android QA uses UI-tree-derived taps.

## Transfer to another machine

The optional `artifacts/m1-handoff.bundle` contains unpublished commits only and requires
M0 base5522fae (available from origin). Clone/fetch origin first, fetch the bundle's
crossdeck-3.0 ref, then fast-forward the local crossdeck-3.0 branch. Do not copy OS-bound
protected keys/app databases; pair that machine normally. Hardware evidence above is
from the original machine. Same-machine continuation is preferred for final OS tests.

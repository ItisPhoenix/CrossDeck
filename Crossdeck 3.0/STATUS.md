# Status

M0: ACCEPTED — foundations and exploratory spikes, with documented prototype pivots.
M1–M9: not started; outside current authorization.

## M0 checklist
- [x] Tool preflight and idempotent bootstrap; repeat run and CheckOnly passed
- [x] Rust workspace, brand config and shared design tokens
- [x] CI configuration, CycloneDX SBOM generator and protocol v0
- [x] Bench harness; QUIC loopback, real LAN and real UDP impairment measurements
- [x] Windows/Android glass spikes; light/dark screenshots
- [x] Live Android-to-PC H.264 prototype; documented adb/FFplay and measurement pivots
- [x] Local format, lint, tests and review
- [x] Hosted CI passed; milestone commit/tag prepared for the final combined push

## Measurements — 2026-11-14

| Experiment | Samples | p50 | p95 | p99 |
| --- | --- | --- | --- | --- |
| PC loopback QUIC RTT | 1000 | 0.492 ms | 0.788 ms | 2.214 ms |
| Moto g85 → PC LAN QUIC RTT | 1000 | 11.742 ms | 21.133 ms | 27.299 ms |
| Loopback, 1% UDP loss, 0–2 ms requested serial jitter | 100 | 31.201 ms | 47.198 ms | 217.978 ms |

Raw results: docs/results/. Ten warmups and TLS handshake excluded. Phone WiFi
192.168.1.4 → PC Ethernet 192.168.1.11; actual LAN, no adb forwarding. UDP impairment
uses real deterministic drops and serial delays; QUIC recovery is real. This is not
an accurate WiFi channel model or a throughput test. Loopback maximum: 102.165 ms
under concurrent toolchain builds. No regression threshold derived from these probes.

H.264: 1080×1920, 32 decoded frames in a five-second mostly-static capture. Live PC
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
  coverage fixed. Later UDP harness changes tested RED→GREEN and self-reviewed.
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
M1 remains unauthorized and unstarted.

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

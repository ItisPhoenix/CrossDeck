# Architecture — M0

`crates/core-types` consumes shared brand metadata. `crates/protocol` contains only
the strict v0 probe frame. `xtask` runs real QUIC echo measurements. All other named
workspace crates reserve the locked architectural boundaries and have no implementation.

`apps/windows` is Tauri 2 + Svelte 5 + TypeScript + Tailwind. Native host tries Mica,
then Acrylic, then a solid background. The UI exposes explicit theme and transparency
switches. It does not connect devices. `apps/android` is Kotlin + Compose, API 31+,
with RenderEffect-backed decorative blur and sharp, opaque content cards.

`brand.json` is authoritative for product name, ids, accent and repository URL.
`scripts/sync-config.mjs` projects it into the Tauri configuration and Android assets;
Gradle reads the Android application id directly from it. Namespace remains a source
namespace so renaming a product never requires moving Kotlin source directories.
`design/tokens.json` is consumed by both shells. No OS permission or identity is requested.

No production cryptography, database, pairing, media transport or command engine in M0.
UniFFI is the selected future bridge, not a working native bridge yet.

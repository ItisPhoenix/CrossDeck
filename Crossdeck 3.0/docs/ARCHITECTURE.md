# Architecture — M1

Rust owns device identity, authenticated transport, encrypted trust and session state.
Thin Tauri/Svelte and Compose/UniFFI shells own rendering and forced OS integrations.

- `identity`: persistent self-signed certificate/key, certificate fingerprint, TLS-exporter numeric comparison.
- `store`: SQLite with AES-GCM encrypted payloads and row-id AAD. OS-wrapped master keys; no silent key regeneration.
- `transport`: pinned mutual TLS 1.3 over QUIC; TCP/TLS fallback with bounded multiplexed control frames and heartbeats.
- `discovery`: untrusted mDNS and bounded IPv4 subnet hints. Cached candidates race; successful authenticated addresses persist.
- `session`: explicit pairing window, bilateral confirmation, minimal initial permissions, revoke and capped retries.
- `platform-windows`: DPAPI, network/resume callbacks, per-user startup, singleton guard and optional anonymous BLE nudge.
- `platform-android-bridge`: real UniFFI object facade over the same engine; generated Kotlin/JNA bindings.
- Android shell: Keystore-wrapped master key, AtomicFile persistence, foreground connected-device service, boot/network callbacks and permission guidance.

UI state is a public JSON snapshot, not a fake connection timer. Commands are bounded
and validated. No clipboard, file, mirroring or command-execution feature exists yet.
Other feature crates still reserve future architectural boundaries. M2 is not started.

One `brand.json` controls names, ids, accent and URLs. Shared `design/tokens.json` drives
both shells. Inter and original icons are bundled with their licenses. Native top-level
glass has solid/contrast/reduced-motion fallbacks; content remains legible and near-solid.

Local timing journals contain only fixed event names, process ids and timestamps, stop
at 1 MiB, and never expose names, addresses, keys, codes or content. They support actual
acceptance measurements; journal failure never changes trust or connection behavior.

Protocol schema, bounds and reference vectors: [PROTOCOL](PROTOCOL.md).
Evidence and explicit OS timing boundary: [STATUS](../STATUS.md).

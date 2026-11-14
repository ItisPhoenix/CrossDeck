# CrossDeck 3.0

MIT-licensed, local-first Android + Windows ecosystem. M0 development foundation.
**Not a finished application. No pairing, clipboard, files or mirroring features yet.**

Current evidence and blockers: [STATUS.md](STATUS.md). Build choices: [DECISIONS.md](DECISIONS.md).
Start with [toolchain](docs/TOOLCHAIN.md) and [spike guide](docs/USER_GUIDE.md).

- Rust workspace and real QUIC RTT probe: `cargo xtask bench 1000`
- Windows: Tauri 2 / Svelte 5 glass spike
- Android: Kotlin / Compose glass spike, Android 12+
- One brand config and shared design tokens

See [architecture](docs/ARCHITECTURE.md), [protocol v0](docs/PROTOCOL.md),
[security boundaries](docs/SECURITY.md) and [design evidence](docs/design/README.md).

Unsigned Windows builds can show Unknown Publisher. Android APKs are sideloaded.
No demo GIF is published until an actual end-to-end feature exists.

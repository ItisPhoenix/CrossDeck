# Security — foundations threat model

| Threat | Planned mitigation | M0 status |
| --- | --- | --- |
| Rogue LAN device | Pinned mutual TLS, PAKE, rate limits, scoped permissions | Not implemented; probe carries only a sequence number |
| Stolen phone | OS-keystore protected storage, revocation | Not implemented; no stored user data |
| Imported malicious profile | Review before commands or launches | No importer or execution exists |
| Clipboard snooping | Sensitive-item exclusion, encrypted history | No clipboard access exists |
| Path traversal/symlink escape | Validated relative paths, handle-based containment | No transfer receiver exists |
| Command injection | Structured invocation, explicit approval boundary | No command runner exists |

Probe uses maintained Quinn/rustls/rcgen; no custom cryptography. LAN probe is opt-in,
one-client, bounded and unauthenticated on the client side: do not expose it publicly.
Production trust must not reuse this ephemeral test certificate scheme.
No telemetry or account service. Dependency installation and CI contact official registries.

Report security problems privately through GitHub's repository security reporting if
enabled. Do not put credentials or private clipboard contents into public issues.

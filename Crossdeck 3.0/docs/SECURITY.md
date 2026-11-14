# Security — M1

| Threat | Implemented boundary / remaining scope |
| --- | --- |
| Rogue LAN device | Mutual TLS 1.3 certificate possession, explicit fingerprint pins, two-screen TLS-exporter code comparison, bounded pairing window, attempt spacing/lockout |
| Stolen locked device | DPAPI/Android Keystore wrapped master; AES-GCM SQLite payloads; revoke. This does not defeat a compromised unlocked OS or database rollback by its owner |
| Imported malicious profile | No importer or command engine yet; future imports must require review |
| Clipboard snooping | No clipboard feature/access yet |
| Transfer traversal / symlink escape | No transfer receiver yet |
| Command injection | No action/command execution feature; typed bounded device-control protocol only |

A candidate encrypted channel is not trust. Background startup does not open pairing.
The visible onboarding page opens a 120-second window. Both matching-code confirmations
are required before trust is stored; new permissions are empty. Revoke updates the live
allowlist and closes active channels. Changed or unknown pins cannot silently reconnect.

Cryptography is provided by Quinn/rustls/rcgen/ring/SHA256 libraries. The custom verifier
only implements explicit pin/pair-window policy; rustls still verifies handshake
signatures. TCP fallback uses the same mutual authentication, not plaintext fallback.
No PIN route exists in M1; a future PIN route must use a maintained PAKE.

SQLite values are encrypted with fresh nonces and authenticated row ids. Schema, row ids
and operational SQLite metadata are visible. Missing/corrupt/mismatched key material
fails closed; existing trust is never silently overwritten. Android AtomicFile supplies
synced atomic key commit and backup recovery. Logs contain no keys/codes/content.

Discovery is an untrusted hint source. mDNS/subnet or generic BLE advertisements confer
no trust. Candidates, queues, handshake concurrency, frame size and timeouts are bounded.
Anonymous BLE carries a product UUID only, never a device-specific application payload.
No cloud, accounts or telemetry service. Dependency installation/CI contact registries.

Reviews and actual tests are recorded in STATUS.md/DECISIONS.md. No production security
certification is claimed. Report vulnerabilities privately through repository security
reporting when enabled; never post key files, app databases or private clipboard content.

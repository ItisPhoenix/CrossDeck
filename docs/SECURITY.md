# Security — M2

| Threat | Implemented boundary / remaining scope |
| --- | --- |
| Rogue LAN device | Mutual TLS 1.3 certificate possession, explicit fingerprint pins, two-screen TLS-exporter code comparison, bounded pairing window, attempt spacing/lockout |
| Stolen locked device | DPAPI/Android Keystore wrapped master; AES-GCM SQLite payloads; revoke. This does not defeat a compromised unlocked OS or database rollback by its owner |
| Imported malicious profile | No importer or command engine yet; future imports must require review |
| Clipboard snooping & leak | AES-256-GCM encrypted history; sensitive-content filtering (credit card Luhn); OS flags `ExcludeClipboardContentFromMonitorProcessing` / `CanIncludeInClipboardHistory`; zero raw clipboard logging in Android logcat |
| Transfer traversal / symlink escape | No general file transfer engine yet; clipboard file references bound to explicit paths and sanitized file provider URIs |
| Command injection | No action/command execution feature; typed bounded device-control protocol only |

A candidate encrypted channel is not trust. Background startup does not open pairing.
The visible onboarding page opens a 120-second window. Both matching-code confirmations
are required before trust is stored; new permissions are empty. Revoke updates the live
allowlist and closes active channels. Changed or unknown pins cannot silently reconnect.

Cryptography is provided by Quinn/rustls/rcgen/ring/SHA256/BLAKE3 libraries. The custom verifier
only implements explicit pin/pair-window policy; rustls still verifies handshake
signatures. TCP fallback uses the same mutual authentication, not plaintext fallback.
No PIN route exists in M1/M2; a future PIN route must use a maintained PAKE.

SQLite values are encrypted with fresh nonces and authenticated row ids. Schema, row ids
and operational SQLite metadata are visible. Missing/corrupt/mismatched key material
fails closed; existing trust is never silently overwritten. Android AtomicFile supplies
synced atomic key commit and backup recovery. Android logs contain only item metadata lengths,
never raw clipboard text, URLs, cards, or image contents.

### Clipboard Security & Sensitive Exclusion
1. **Credit Card Exclusion:** Automatic Luhn algorithm verification detects credit card numbers in text, HTML plain text, and link variants, excluding them from transmission and database history.
2. **OS Privacy Flags:** Windows `CanIncludeInClipboardHistory` and `ExcludeClipboardContentFromMonitorProcessing` formats are checked before processing.
3. **Redacted Previews:** If sensitive data is flagged, search index previews are masked to `"[Sensitive content excluded]"`.
4. **Android FileProvider Isolation:** Images received on Android are stored in private app cache directory (`files/cache/remote_clip.*`) and exposed via secure content URIs (`androidx.core.content.FileProvider`) with read permissions granted only to target recipient apps.
5. **Encrypted Previews at Rest & Lossless Migration:** Clipboard preview snippets stored in SQLite are encrypted at rest with AES-256-GCM (`preview_nonce` and `preview_ciphertext`) derived from the master key with `{id}:preview` AAD. Search queries execute against a decrypted in-memory index cache, ensuring zero plaintext preview bytes on disk. A transactional migration (`migrate_legacy_previews`) safely re-encrypts any legacy plaintext preview rows, swaps tables atomically with rollback safeguards, and executes `VACUUM; PRAGMA wal_checkpoint(TRUNCATE);` to ensure zero residual plaintext bytes remain in database free-list pages or write-ahead logs.


Discovery is an untrusted hint source. mDNS/subnet or generic BLE advertisements confer
no trust. Candidates, queues, handshake concurrency, frame size and timeouts are bounded.
Anonymous BLE carries a product UUID only, never a device-specific application payload.
No cloud, accounts or telemetry service. Dependency installation/CI contact registries.

Reviews and actual tests are recorded in STATUS.md/DECISIONS.md. No production security
certification is claimed. Report vulnerabilities privately through repository security
reporting when enabled; never post key files, app databases or private clipboard content.

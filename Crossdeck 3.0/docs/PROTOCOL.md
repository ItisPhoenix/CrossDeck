# Protocol v0 — M0 probe

This is a disposable measurement protocol, not the production trusted-device protocol.
No pairing, client authentication, permissions, discovery or application data exists here.

One QUIC/TLS 1.3 connection; one bidirectional stream per request. Server identity is
validated against its exact generated certificate, transferred out of band over USB.
Certificate validation is never disabled. Server accepts one client, with a 10-second
inactivity deadline and a 14-byte maximum frame. Default benchmark binds loopback only.
LAN server mode requires an explicit bind address and a new certificate output path.
Server private keys remain ephemeral in memory. Never use this probe for sensitive data.

| Offset | Bytes | Meaning |
| --- | --- | --- |
| 0 | 4 | ASCII `CDK0` |
| 4 | 2 | Version 0, unsigned big endian |
| 6 | 8 | Sequence number, unsigned big endian |

Each request is exactly 14 bytes followed by stream FIN. Reply must be byte-identical,
then FIN. Reject unknown magic/version, wrong length, extra bytes or sequence mismatch.
Probe errors terminate the measurement rather than silently dropping samples.

RTT uses one monotonic clock, excludes TLS handshake and 10 warmup exchanges. p50/p95/p99
use nearest rank. RTT is not one-way latency or glass-to-glass latency.

`cargo xtask bench-impaired 100 1 2` inserts an actual loopback UDP relay, deterministically
drops 1% of received packets and delays forwarded packets by 0–2 ms. The relay serializes
forwarding; this models queued delay, not a calibrated WiFi channel or a throughput test.
QUIC retransmission remains real. Loss/jitter parameters are bounded and tested.
M0 uses RTT to avoid cross-device clock assumptions. Clock-synchronized one-way timestamps
are deferred until the media path exists; no inferred one-way result is published.

Production protocol is intentionally not frozen by this experiment. M1 must define
schema/capability negotiation, device authentication, bounded messages, feature scopes,
revocation and rate limits before carrying clipboard, files or commands.

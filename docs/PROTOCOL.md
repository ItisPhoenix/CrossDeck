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

## M1 control protocol (candidate; no feature payloads)

Both transports negotiate TLS 1.3 and ALPN `crossdeck/1`. Both present their persistent
self-signed device certificate and prove possession via rustls's TLS handshake signature
verification. Known devices require the pinned leaf-certificate SHA-256 fingerprint.
Unknown certificates are accepted only during a visible, owner-initiated 120-second
pairing window. This establishes an encrypted candidate channel, not device trust.

Each control payload starts with byte `01`, followed by Postcard 1.x encoding of this
schema. Integers/enum tags use unsigned LEB128; strings are length-prefixed UTF-8; booleans
are `00`/`01`. Field order is significant. Entire payload is limited to 2048 bytes.

| Enum tag | Message | Ordered fields |
| --- | --- | --- |
| 0 | Hello | name:string, platform:string, trusted:bool, listening_port:u16 |
| 1 | Approval | accepted:bool |
| 2 | Heartbeat | none |
| 3 | Revoked | none |
| 4 | Ack | none |

Reference vectors (decimal bytes; regression-tested): Hello(`PC`,`windows`,false,45455)
is `[1,0,2,80,67,7,119,105,110,100,111,119,115,0,143,227,2]`; Approval(true) is
`[1,1,1]`, Heartbeat `[1,2]`, Revoked `[1,3]`, and Ack `[1,4]`.

Hello must be first in both directions; names contain 1–64 non-control Unicode characters,
platform is `windows`, `android` or test-only `test`, and listening_port must be nonzero.
The reconnect address uses the observed authenticated peer IP plus its declared listening
port, never a TCP client's temporary source port. Advertised LAN addresses remain hints.
Unknown versions, tags, trailing bytes, oversize/truncated frames and unexpected message
sequences terminate the candidate/session. No clipboard, file, input or command message
exists in M1, and new trusted records start with an empty permission list.

QUIC uses one bounded bidirectional stream per request and a bounded reply, both followed
by FIN. TCP/TLS uses a 4-byte big-endian frame length (9–2057), then a one-byte kind,
8-byte big-endian nonzero request id, and 0–2048 payload bytes. Kinds: 1=request,
2=response, 3=ping, 4=pong. Ping/pong have no payload. At most eight pending requests and
eight queued incoming requests; requests time out after two seconds. TCP heartbeat is
250 ms and idle deadline 1200 ms. QUIC uses equivalent keepalive/idle limits. TCP starts
300 ms behind QUIC; the first authenticated successful candidate wins.

Both endpoints derive 32 bytes from the completed TLS exporter with label
`EXPORTER-CrossDeck-pair-v1` and empty context. Interpret the first four bytes as unsigned
big-endian, modulo 1,000,000, and display exactly six decimal digits. Owners compare the
codes on both screens and confirm on both; only then is the peer certificate persisted.
This is numeric comparison, not a PIN/PAKE path. Pairing expiry is bounded by the original
local window; one pending pairing is allowed, attempts are spaced two seconds apart,
and five failed attempts close pairing for sixty seconds. No TOFU auto-approval.

Revoke deletes the encrypted trust row, removes the live TLS allowlist entry, sends a
best-effort authenticated revocation and closes the channel. If one side reports that
trust is missing, the other must also return to bilateral confirmation; it must not
silently reconstruct trust. Known-peer reconnect requires no approval. The lower
fingerprint initiates automatic reconnect to prevent competing duplicate channels.

## M2 Clipboard protocol

Extends the control channel with message tag 5 for authenticated bidirectional clipboard exchange over mutual TLS 1.3 QUIC and TCP streams:

| Enum tag | Message | Ordered fields |
| --- | --- | --- |
| 5 | Clipboard | item: ClipboardItem |

### ClipboardItem schema (Postcard serialized)
- `id`: String (UUID v4)
- `hlc`: HybridLogicalClock (`physical_time_ms: u64`, `logical_counter: u32`, `node_id: String`)
- `content_hash`: `[u8; 32]` (BLAKE3 hash over payload)
- `byte_size`: `usize`
- `kind`: `ClipboardKind` (`Text`, `Html`, `Link`, `Image`, `Files`)
- `preview`: String (max 120 chars, sensitive previews redacted to `"[Sensitive content excluded]"`)
- `created_at_ms`: `u64`
- `payload`: `ClipboardPayload`

### ClipboardPayload variants
- `Text(String)`
- `Html { html: String, plain_text: Option<String> }`
- `Link(String)`
- `Image { mime_type: String, data: Vec<u8>, width: Option<u32>, height: Option<u32>, thumbnail: Option<Vec<u8>> }`
- `Files { files: Vec<FileEntry>, total_size: u64 }` where `FileEntry { name: String, size: u64, path: Option<String> }`

### Loop prevention & causal ordering
- Each peer maintains an `EchoDetector` with bounded LRU caches (500 hashes, 500 item IDs).
- Before broadcast, the originating peer records the local item in its `EchoDetector`.
- Upon receipt, the receiver checks `EchoDetector`: if hash or ID is already seen, the item is silently dropped without re-broadcasting.
- On Windows, local clipboard writes are tracked by hash to prevent `WM_CLIPBOARDUPDATE` from echoing locally applied remote clips.
- On Android, `ConnectionService` labels applied clips with `"CrossDeck"` and tracks `lastAppliedTime` (5-second suppression window).
- HLC causality guarantees monotonic time progression even across clock skews between paired devices.

### Bounded backpressure & transport timeouts
- Incoming remote clipboard items are held in an in-memory queue with bounded capacity of 20,000 items.
- Producers wait on `clipboard_rx_space_condvar` when the queue reaches capacity. If space is not cleared within 5 seconds, an explicit backpressure error is returned, preventing silent FIFO item drops.
- Microsecond consumer notifications are delivered via `clipboard_rx_condvar.notify_one()`.
- QUIC bidirectional stream frame reads for clipboard payloads timeout after 15 seconds, supporting multi-megabyte image transfers under heavy system load.

## M3 File Transfer protocol

Extends the wire protocol with message tags 6 through 13 for secure peer-to-peer chunked file and folder transfers over mutual TLS 1.3 QUIC streams:

| Enum tag | Message | Ordered fields |
| --- | --- | --- |
| 6 | TransferOffer | manifest: TransferManifest |
| 7 | TransferAccept | transfer_id: String, accepted: bool, resume_offsets: Vec<(u32, u64)>, reason: Option<String> |
| 8 | TransferChunk | header: ChunkHeader, data: Vec<u8> |
| 9 | TransferPause | transfer_id: String |
| 10 | TransferResume | transfer_id: String |
| 11 | TransferCancel | transfer_id: String, reason: String |
| 12 | TransferAck | transfer_id: String, file_index: u32, offset: u64 |
| 13 | TransferCompleted | transfer_id: String |

### TransferManifest & ChunkHeader schemas
- `TransferManifest`:
  * `transfer_id`: String (UUID v7 / unique string)
  * `sender_device_id`: String
  * `receiver_device_id`: String
  * `total_bytes`: `u64` (64-bit offsets supporting files >= 20 GB)
  * `total_files`: `u32`
  * `priority`: `TransferPriority` (`Low`, `Normal`, `High`)
  * `files`: `Vec<FileEntry>`
    - `file_index`: `u32`
    - `relative_path`: String (normalized forward-slash path, directory structures preserved)
    - `size`: `u64`
    - `sha256`: `[u8; 32]` (whole file SHA-256)
    - `blake3`: `[u8; 32]` (whole file BLAKE3)
- `ChunkHeader`:
  * `transfer_id`: String
  * `file_index`: `u32`
  * `offset`: `u64`
  * `data_len`: `u32`
  * `is_last_chunk`: bool
  * `chunk_sha256`: `[u8; 32]`
  * `chunk_blake3`: `[u8; 32]`

### Stream prioritization & large file streaming
- Quinn stream prioritization:
  * High priority: 5
  * Normal priority: 0
  * Low priority: -5
  * Clipboard traffic runs with higher priority, guaranteeing that large file transfers never starve real-time clipboard updates.
- Chunk streaming is bounded to 64 KB–2 MB chunks with buffered I/O, ensuring stable constant memory utilization even for files larger than 20 GB.

### Resumability & integrity verification
- Prior to transfer commencement, the receiver inspects existing destination and `.part` temporary files, returning `resume_offsets` in `TransferAccept`.
- Streaming resumes strictly from the negotiated chunk byte offset.
- Dual concurrent streaming hashers compute both SHA-256 and BLAKE3 on ingestion without duplicated memory allocation.
- Incomplete chunks are assembled inside `<destination>.part` files and only promoted to the final destination via atomic rename after full cryptographic verification.

### Path validation & security boundaries
- Path traversal protection rejects relative path components with `..`, drive letters, or absolute paths.
- NT Alternate Data Streams (ADS) containing `:` and Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`) are rejected unconditionally.
- Name collision handling resolves conflicts using deterministic increment counters `filename (1).ext` or UUID fallback.


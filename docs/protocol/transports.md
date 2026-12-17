# Transport profiles

The dialing device is the initiator. It MUST know the expected remote public key before opening a connection. Both sides MUST authenticate the current session and bind that identity to the membership proof. Reject self-connections. Never send a bearer token in connection metadata, a URL, logs or early data.

## Isolated transport

Choose one private IPv4 address on the local computer and bind both the listener and outgoing sockets to it. A LAN route is `{"lan":"10.1.2.3:45123"}`. Accept only 10/8, 172.16/12, 192.168/16 or exactly 127.0.0.1, with TCP ports 1024–65535. Loopback can talk only to loopback. Reject DNS names, alternate number syntaxes, multicast, public addresses and crossing between LAN and Internet profiles. The caller may request port zero locally. Only the actual bound port may be published.

Use one full-duplex TCP connection with TCP_NODELAY. Perform [Noise](https://noiseprotocol.org/noise.html) with protocol name `Noise_NN_25519_ChaChaPoly_BLAKE2s` and prologue `p2p-room/1`, both ASCII without a terminating zero. No pre-shared keys or static Noise keys are used. Generate new X25519 ephemeral keys for every connection. Every record starts with an unencrypted `u16` byte count followed by exactly that many bytes. The count excludes its own two bytes.

| Order | Direction | Contents of the record | Length |
| ---: | --- | --- | ---: |
| 1 | Initiator → responder | Noise NN message 1, `e` and empty payload | 32 |
| 2 | Responder → initiator | Noise NN message 2, `e, ee` and authenticated empty payload | 48 |
| 3 | Responder → initiator | Protected responder identity | 112 |
| 4 | Initiator → responder | Protected initiator identity | 112 |

After message 2, retain the 32-byte handshake hash `h` and split the Noise state. Each direction uses an independent Noise transport nonce starting at zero. Use the Noise implementation's transport encrypt/decrypt functions with empty associated data. The 16-byte authentication tag is included in the record length. Do not include the outer length as associated data.

An identity plaintext is `raw_device_key || signature`, 96 bytes. The responder signs `input("lan-responder", h)` and the initiator signs `input("lan-initiator", h)`. The initiator MUST verify the responder key and signature against the pinned destination before returning its own identity. Reject a mismatch, empty or unexpected handshake payload, failed authentication or repeated nonce. Use a new handshake after any record error. A successful Noise NN exchange alone does not prove identity.

### TCP fragmentation

Application records start with nonce 1 in each direction. A protected record carries at most 60,000 plaintext bytes. For each frame `f` form `BE32(len(f)) || f` and partition into consecutive 60,000-byte plaintext records. Encrypt each independently. All except the last MUST be full. Never combine two application frames in the same record.

The first plaintext record has exactly `min(60000, 4 + len(f))` bytes. Validate the class and length there. Each continuation has exactly `min(60000, remaining)` plaintext bytes. Protected lengths must be between 17 and 60,016. Close the connection on an unexpected fragment or timeout to preserve nonce synchronization.

For example a 60,000-byte application frame uses two records with ciphertext lengths 60,016 and 20. A small control frame can be written as a single protected record. The application chooses control or audio between frames and may drop queued video under pressure. TCP loss or a very large frame can delay audio on this profile.

## Internet transport

Use an [Iroh endpoint](https://docs.rs/iroh/1.7.0/iroh/endpoint/presets/struct.Minimal.html) compatible with the 1.7.0 transport, its mutually authenticated QUIC identity and NAT traversal. The reference implementation selects the Minimal preset, explicitly enables `RelayMode::Default`, uses the server-specific device key as the endpoint secret and offers exactly the ALPN bytes `p2p-room/1`. It supplies a known endpoint ID and trusted relay hint directly. It does not publish a room, query an application tracker or enable the public endpoint lookup preset.

Plain QUIC alone cannot dial this profile. A client must implement or reuse the Iroh transport and validate the peer's authenticated endpoint ID. The authenticated endpoint ID is the Ed25519 public key in the rest of this specification. A relay can assist discovery of direct paths and carry encrypted bytes when necessary. Relays may see endpoint identifiers, connection timing, addresses and traffic volume. Access, capacity and latency depend on external infrastructure.

An Internet client MAY provide a local **relay-only** preference. When enabled, remove all direct IP transports before binding the endpoint. Do not advertise IP candidates, probe peer addresses, or fall back to a direct path on failure. The Rust implementation uses [`clear_ip_transports()`](https://docs.rs/iroh/latest/iroh/endpoint/struct.Builder.html#method.clear_ip_transports) and checks for unexpected IP sockets. This choice does not change the ALPN, relay hint or any signed object. A single device can impose it on its own links with ordinary clients. Other members can still establish direct paths with each other. A transport relay can see the source address. This option does not erase addresses previously learned by other members and does not guarantee anonymity.

### Relay hints

A route is `{"quic":"Q1lS11PfbYw"}`. This value is `b64(SHA256(ASCII(canonical_relay_url))[0:8])`. Clients resolve only locally trusted codes. Never fetch a URL supplied by an invitation or an untrusted contact. Reject unknown or ambiguous codes. The code is a lookup hint with no authorization role. Signatures cover the address advertisement or offer.

The draft interoperability set is the Iroh 1.7.0 production map. The trailing DNS dot and URL slash are part of each hash input.

| Hint | Canonical input |
| --- | --- |
| `Q1lS11PfbYw` | `https://use1-1.relay.n0.iroh.link./` |
| `EX_ApcIXrG8` | `https://usw1-1.relay.n0.iroh.link./` |
| `A41P5bBDyS4` | `https://euc1-1.relay.n0.iroh.link./` |
| `LjZYeZT0Ofg` | `https://aps1-1.relay.n0.iroh.link./` |

A deployment can agree on a private trusted map out of band. All its clients must support those codes. Moxim defaults to the listed set. It can also use a single explicitly imported private relay per room. Rotating to a new home relay requires a fresh signed advertisement. Existing invitations contain only their original hint. When using the Rust implementation with the optional `custom-relays` feature, call `install_relay_profile` with trusted HTTPS URLs before the first Internet operation. No message can change this profile or install trust anchors. The [network lab](../../tests/network-lab/README.md) demonstrates a private relay.

### Optional private network credential

A client's private deployment configuration is separate from the room protocol. A client that only accepts the four public hints can interoperate on the default network. To support the optional reference operator, import a credential only by explicit local action over a trusted channel. The operator's access grant is independent of every room membership grant. Do not use peer messages, QR redirects or remote URLs to install this credential automatically.

```text
P2PN1- || b64(UTF8(JSON({"url":canonical_https_origin,"certificate":b64(der),"token":b64(secret)})))
```

Use the same unpadded URL-safe base64 as for room messages. Reject unknown or duplicate object keys, an input over 8,192 bytes, tokens other than 32 random bytes, and DER trust anchors outside 1–4,096 bytes. Require exactly one canonical HTTPS origin, at most 512 ASCII bytes, root path, nonzero port, no user information, query or fragment. Strip default port 443. DNS names have a trailing dot. IP literals use their canonical form. Validate the certificate as a trust anchor for this relay only.

For the local network ID, build the following JSON array. Serialize as compact UTF-8, without spaces, in the order shown. Use the full Base64URL-encoded SHA-256 digest of those bytes.

```text
["peer-rooms/relay/1",["https://relay.example.org.:8443/"],["<b64(SHA256(der))>"]]
```

The general Rust profile sorts the canonical URL strings and certificate digests independently in ascending ASCII order before serialization. A private credential has exactly one of each. Show the URL and full network ID to the user and compare with the operator via a second trusted channel. This ID binds the TLS configuration. It excludes the replaceable token. The eight-byte route hint alone cannot authenticate an operator. Protect saved credentials at rest and refuse to start a saved room under a different network ID.

Bind the profile to the room before any Internet operation for that room. Clients managing multiple rooms in one process must keep each endpoint's relay list, trust roots, route validation and credentials scoped to its selected network. For a private endpoint, replace all default relay entries and trust only the supplied TLS root for this relay. Verify the certificate name and lifetime normally. In the native Iroh relay handshake send `Authorization: Bearer <b64(secret)>` over HTTPS. The reference operator accepts this header only. Do not put the token in a URL. Do not send it to a public relay, a room peer or a log. A denial should be reported without reflecting untrusted error text. Do not fall back to public infrastructure after a failure.

Private deployments use the same QUIC ALPN, signed invitations and session messages as other Internet rooms. A member still needs a separate `P2P1-` offer to enroll. Network credentials never appear in a room invitation, a contact, a recovery card or a diagnostic report. See [Self-hosting](../../mesh/relay/README.md) for an operator implementation.

### Path changes

When both peers have an authenticated direct path and relay fallback, prefer in-place QUIC migration over dropping the session. The reference client uses a 950 ms idle timeout on ordinary direct paths with a 350 ms per-path keepalive interval. QUIC can extend this timeout with its loss recovery estimate. Iroh keeps a longer timeout on the relay path. A relay-only endpoint keeps the transport defaults. These are local tuning choices. No wire object depends on the timers.

Continue using the current membership, sequencing and stream keys when QUIC changes its selected path within a connection. Do not trigger a coordinator election or reset per-link history solely because a path changes. A stalled path can still interrupt voice and video. After a complete connection failure, authenticate the new connection normally.

### Multiplexing

The initiator opens exactly two bidirectional streams in order. Write a single unframed byte `0x00` at the start of the first and `0x02` at the start of the second. The responder consumes those bytes and replies on the same streams without sending a preface of its own. There are no unidirectional streams.

- Stream 0 carries control, with higher send priority. Write `BE32(len(f)) || f` for each frame in either direction. The frame still starts with class byte 0.
- The second stream carries video with the same framing and class byte 2. Video must never appear on the first stream.
- Each QUIC datagram carries exactly one class 1 audio frame with no length prefix. Loss and reordering are expected.

The three paths have no common ordering. In particular a new content key may arrive before the last video packet of the previous epoch. Ignore early media until both the membership and the channel-specific media state are established. Close on a required stream failure. Reconnect with a fresh transport.

Reference timeouts are 18 seconds for an Internet dial, 5 seconds for LAN setup or a blocked write, and 10 seconds for application admission after opening a link. Limit simultaneous handshakes, pending bytes, streams and per-peer queues. The reference grants two bidirectional streams, zero unidirectional streams, a 2,100,000-byte stream receive window and a 3,145,728-byte connection receive window. The unacknowledged send window is 1,048,576 bytes. The reference transport sets the QUIC packet threshold to 12 and the loss time threshold to 1.35 times RTT to accommodate bursts of out-of-order packets. These are tuning parameters.

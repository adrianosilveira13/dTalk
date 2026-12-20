# Transport profiles

The dialing device is the initiator. It MUST know the expected remote public key before opening a connection. Both sides MUST authenticate the current session and bind that identity to the membership proof. Reject self-connections. Never send a bearer token in connection metadata, a URL, logs or early data.

## Mandatory Noise session

Use [Noise XX](https://noiseprotocol.org/noise.html) with the exact ASCII protocol name `Noise_XX_25519_ChaChaPoly_BLAKE2s`, no terminator or pre-shared key. Each connection generates both a fresh ephemeral X25519 key pair and a fresh X25519 pair for the Noise static role. Keep the Ed25519 device key separate from both. The [libp2p Noise specification](https://github.com/libp2p/specs/blob/master/noise/README.md) explains the signed-static approach. Manga defines its own proof encoding, prologue and framing.

The prologue is the ASCII carrier label `p2p-room/2/tcp` or `p2p-room/2/quic` followed by one zero octet and the 32 raw bytes of this server's public key. Both parties must know this key before connecting. A handshake record consists of a clear `BE16` byte count followed by exactly one Noise message. The count excludes its own two bytes.

| Order | Direction | Noise tokens and encrypted payload where applicable | Byte count |
| ---: | --- | --- | ---: |
| 1 | Initiator → responder | `e`, empty payload | 32 |
| 2 | Responder → initiator | `e, ee, s, es`, responder proof | 192 |
| 3 | Initiator → responder | `s, se`, initiator proof | 160 |

Each proof is `raw_device_public_key || Ed25519.Sign(device_key, input("noise-xx", raw_noise_static_public_key))`, exactly 96 bytes. Use the sender's 32-byte X25519 static public key recovered from this handshake. Apply the [signature domains](encoding.md#signed-values) literally. The initiator MUST authenticate the responder against the pinned destination before returning its own proof. On QUIC each device must also equal the remote transport identity observed by its counterpart. Reject missing or malformed proofs, self-connections, wrong prologues, early data and non-exact lengths.

After completing XX and validating the remote proof, split the Noise state into its two directional transport ciphers. Use the implementation's Noise transport encrypt/decrypt functions with empty associated data. A separate admission or reconnection exchange [authorizes each device](admission.md). Use a fresh connection and fresh handshake on failure. Never retry with the draft 1 transport.

### Record numbers

Per direction set `R = 2^62`. Every lane starts at record number zero. Use the Noise nonce `base + number`, incrementing once per record sent in the lane. Never reuse a sender or reset a counter under the same keys. Stop before the number reaches `R`. Never use the fourth interval.

| Carrier | Lane | Nonce base | Number on wire |
| --- | --- | ---: | --- |
| TCP | All classes on one stream | 0 | Implicit |
| QUIC | Control stream | 0 | Implicit |
| QUIC | Audio datagram | `R` | `BE64(number)` |
| QUIC | Video stream | `2 × R` | Implicit |

### Ordered record framing

For each application frame `f` form `BE32(len(f)) || f` and partition it into consecutive 60,000-byte plaintext records. Protect each record independently. Send `BE16(ciphertext_length) || ciphertext`, including the 16-byte authentication tag in the byte count. Do not combine two application frames in the same record.

The first plaintext record has exactly `min(60000, 4 + len(f))` bytes. Validate the class and length there. Each continuation has exactly `min(60000, remaining)` plaintext bytes. Protected lengths must be between 17 and 60,016. Close the connection on authentication, fragment or timeout errors.

For example a 60,000-byte application frame uses two records with ciphertext lengths 60,016 and 20. A small control frame fits one protected record. The first ordered application record in each lane uses number zero.

## Isolated transport

Choose one private IPv4 address on the local computer and bind both the listener and outgoing sockets to it. A LAN route is `{"lan":"10.1.2.3:45123"}`. Accept only 10/8, 172.16/12, 192.168/16 or exactly 127.0.0.1, with TCP ports 1024–65535. Loopback can talk only to loopback. Reject DNS names, alternate number syntaxes, multicast, public addresses and crossing between LAN and Internet profiles. The caller may request port zero locally. Only the actual bound port may be published.

Use one full-duplex TCP connection with TCP_NODELAY. Run the mandatory Noise handshake with the TCP prologue, then send all three classes with ordered record framing. The sender can prioritize audio between frames. TCP loss or a large video frame can delay audio on this profile.

## Internet transport

Use an [Iroh endpoint](https://docs.rs/iroh/1.7.0/iroh/endpoint/presets/struct.Minimal.html) compatible with the 1.7.0 transport, its mutually authenticated QUIC identity and NAT traversal. The reference implementation selects the Minimal preset, explicitly enables `RelayMode::Default`, uses the server-specific device key as the endpoint secret and offers exactly the ALPN bytes `p2p-room/2`. It supplies a known endpoint ID and trusted relay hint directly. It does not publish a room, query an application tracker or enable the public endpoint lookup preset.

Plain QUIC alone cannot dial this profile. A client must implement or reuse the Iroh transport and validate the peer's authenticated endpoint ID. The authenticated endpoint ID is the Ed25519 public key in the rest of this specification. A relay can assist discovery of direct paths and carry encrypted bytes when necessary. Relays may see endpoint identifiers, connection timing, addresses and traffic volume. Access, capacity and latency depend on external infrastructure.

An Internet client MAY provide a local **relay-only** preference. When enabled, remove all direct IP transports before binding the endpoint. Do not advertise IP candidates, probe peer addresses, or fall back to a direct path on failure. The Rust implementation uses [`clear_ip_transports()`](https://docs.rs/iroh/latest/iroh/endpoint/struct.Builder.html#method.clear_ip_transports) before binding and rejects unexpected IP sockets, IP candidates and non-relay paths. Repeat those checks for the endpoint lifetime. On loss of all active relay connections, drop affected peers and wait for a permitted route. Persist explicit consent before recreating an endpoint with direct support. This choice does not change the ALPN, relay hint or any signed object. A single device can impose it on its own links with ordinary clients. Other members can still establish direct paths with each other. A transport relay can see the source address. This option does not erase addresses previously learned by other members and does not guarantee anonymity.

### Relay hints

A route is `{"quic":"Q1lS11PfbYw"}`. This value is `b64(SHA256(ASCII(canonical_relay_url))[0:8])`. Clients resolve only locally trusted codes. Never fetch a URL supplied by an invitation or an untrusted contact. Reject unknown or ambiguous codes. The code is a lookup hint with no authorization role. Signatures cover the address advertisement or offer.

The draft interoperability set is the Iroh 1.7.0 production map. The trailing DNS dot and URL slash are part of each hash input.

| Hint | Canonical input |
| --- | --- |
| `Q1lS11PfbYw` | `https://use1-1.relay.n0.iroh.link./` |
| `EX_ApcIXrG8` | `https://usw1-1.relay.n0.iroh.link./` |
| `A41P5bBDyS4` | `https://euc1-1.relay.n0.iroh.link./` |
| `LjZYeZT0Ofg` | `https://aps1-1.relay.n0.iroh.link./` |

A deployment can agree on a private trusted map out of band. All its clients must support those codes. Manga defaults to the listed set. It can also use a single explicitly imported private relay per room. Rotating to a new home relay requires a fresh signed advertisement. Existing invitations contain only their original hint. When using the Rust implementation with the optional `custom-relays` feature, call `install_relay_profile` with trusted HTTPS URLs before the first Internet operation. No message can change this profile or install trust anchors. The [network lab](../../tests/network-lab/README.md) demonstrates a private relay.

### Optional private network credential

A client's private deployment configuration is separate from the room protocol. A client that only accepts the four public hints can interoperate on the default network. To support the optional reference operator, import a credential only by explicit local action over a trusted channel. The operator's access grant is independent of every room membership grant. Do not use peer messages, QR redirects or remote URLs to install this credential automatically.

```text
P2PN1- || b64(UTF8(JSON({"url":canonical_https_origin,"certificate":b64(der),"token":b64(secret)})))
```

Use the same unpadded URL-safe base64 as for room messages. Reject unknown or duplicate object keys, an input over 8,192 bytes, tokens other than 32 random bytes, and DER trust anchors outside 1–4,096 bytes. Require exactly one canonical HTTPS origin, at most 512 ASCII bytes, root path, nonzero port, no user information, query or fragment. Strip default port 443. DNS names have a trailing dot. IPv4 literals use their canonical form. For IPv6 the reference implementation requires a DNS name with an AAAA record, as Iroh Relay 1.7 retains IPv6 brackets in the TLS server name. Validate the certificate as a trust anchor for this relay only.

For the local network ID, build the following JSON array. Serialize as compact UTF-8, without spaces, in the order shown. Use the full Base64URL-encoded SHA-256 digest of those bytes.

```text
["peer-rooms/relay/1",["https://relay.example.org.:8443/"],["<b64(SHA256(der))>"]]
```

The general Rust profile sorts the canonical URL strings and certificate digests independently in ascending ASCII order before serialization. A private credential has exactly one of each. Show the URL and full network ID to the user and compare with the operator via a second trusted channel. This ID binds the TLS configuration. It excludes the replaceable token. The eight-byte route hint alone cannot authenticate an operator. Protect saved credentials at rest and refuse to start a saved room under a different network ID.

Bind the profile to the room before any Internet operation for that room. Clients managing multiple rooms in one process must keep each endpoint's relay list, trust roots, route validation and credentials scoped to its selected network. For a private endpoint, replace all default relay entries and trust only the supplied TLS root for this relay. Verify the certificate name and lifetime normally. In the native Iroh relay handshake send `Authorization: Bearer <b64(secret)>` over HTTPS. The reference operator accepts this header only. Do not put the token in a URL. Do not send it to a public relay, a room peer or a log. A denial should be reported without reflecting untrusted error text. Do not fall back to public infrastructure after a failure.

Private deployments use the same QUIC ALPN, signed invitations and session messages as other Internet rooms. A member still needs a separate `P2P2-` offer to enroll. Network credentials never appear in a room invitation, a contact, a recovery card or a diagnostic report. See [Self-hosting](../../mesh/relay/README.md) for an operator implementation.

### Path changes

When both peers have an authenticated direct path and relay fallback, prefer in-place QUIC migration over dropping the session. The reference client uses a 950 ms idle timeout on ordinary direct paths with a 350 ms per-path keepalive interval. QUIC can extend this timeout with its loss recovery estimate. Iroh keeps a longer timeout on the relay path. A relay-only endpoint keeps the transport defaults. These are local tuning choices. No wire object depends on the timers.

Continue using the current membership, sequencing and stream keys when QUIC changes its selected path within a connection. Do not trigger a coordinator election or reset per-link history solely because a path changes. A stalled path can still interrupt voice and video. After a complete connection failure, authenticate the new connection normally.

### Multiplexing

The initiator opens exactly two bidirectional streams in order. On the first stream send the unframed byte `0x00` and complete the mandatory Noise handshake with the QUIC prologue. Only then open the second stream and send its unframed byte `0x02`. The responder consumes these bytes and replies on the same streams without sending a preface of its own. There are no unidirectional streams.

- The first stream carries control with higher send priority, ordered record framing and class byte 0.
- The second stream carries video, with ordered record framing and class byte 2. The [inner video signature and viewer encryption](media.md) remain mandatory, including on helper links.
- Each datagram carries `BE64(number) || Noise_Encrypt(R + number, f)` for exactly one class 1 audio frame. Its transport size is 8 + 16 + `len(f)`. This number is independent of the media sequence inside `f`.

Follow [Noise section 11.4](https://noiseprotocol.org/noise.html#out-of-order-transport-messages). Keep a replay window of 128 authenticated datagrams in each direction. Drop duplicates and numbers at least 128 behind the highest accepted number. Authenticate before advancing the window or marking a number as received. Reject a number outside the assigned range, a bad tag or a frame on the wrong lane. The Rust reference closes the connection on a record authentication error.

The three paths have no common ordering. In particular a new content key may arrive before the last video packet of the previous epoch. Ignore early media until both the membership and the channel-specific media state are established. Close on a required stream failure. Reconnect with a fresh transport.

Reference timeouts are 18 seconds for an Internet dial, 5 seconds for LAN setup or a blocked write, and 10 seconds for application admission after opening a link. Limit simultaneous handshakes, pending bytes, streams and per-peer queues. The reference grants two bidirectional streams, zero unidirectional streams, a 2,100,000-byte stream receive window and a 3,145,728-byte connection receive window. The unacknowledged send window is 1,048,576 bytes. The reference transport sets the QUIC packet threshold to 12 and the loss time threshold to 1.35 times RTT to accommodate bursts of out-of-order packets. These are tuning parameters.

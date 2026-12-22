# Encodings and trust

## Scalar types

| Symbol | Representation |
| --- | --- |
| `u8`, `u16`, `u32`, `u64` | Unsigned integers with the indicated width. Binary integers are big-endian except inside a standard cryptographic primitive or an explicitly defined file format. In JSON use integer numbers without fraction or exponent. |
| `ms` | A `u64` Unix timestamp in milliseconds, UTC. Use a monotonic timer for intervals and local timeouts. |
| `key` | An Ed25519 public key, 32 bytes. In JSON use exactly 64 lowercase hexadecimal digits. In signed binary inputs use the 32 raw bytes. |
| `b64` | RFC 4648 URL-safe base64 with no padding, whitespace or line breaks. Reject noncanonical encodings. |
| `id` | A `u32` channel ID. Zero is reserved. The separate short device ID space has the same width. |
| `hash` | SHA-256 of the indicated raw bytes. A JSON digest is `b64(hash)`, 43 characters. |
| `name` | 1–24 Unicode scalar values. Trim and collapse whitespace runs to one ASCII space. Reject a received name that is not already in this form. |
| `profile` | `{"name":name,"avatar":u8}` where the avatar is in 0–7. Icons have the same range. |

Names exclude control characters, U+200B–200F, U+202A–202E, U+2066–2069 and U+FEFF. Strings use UTF-8 without a BOM. No Unicode normalization is applied to signed bytes. Clients MUST render received text as text, never as markup or a shell command.

**Lossless integers are essential.** The fixtures include values above `2^53−1`. JavaScript clients need a lossless JSON decoder and a serializer that writes large unsigned integers as decimal number tokens. Rounding, quoting or converting them to signed 64-bit values will break synchronization.

Use a cryptographic random source for keys, tokens, nonces, epochs and IDs. When a nonzero random integer is required, replace zero with one or resample. Do not reuse a key across servers. Key generation MUST be independent of usernames and IP addresses.

## Signed values

A signed envelope has exactly two properties, `{"data":b64,"sig":b64}`. Decode `data` to the original JSON bytes. The signature is 64 bytes of pure Ed25519 over the following concatenation. The zero is one literal octet, and `label` is ASCII.

```text
prefix = "p2p-room/2/" for invite, route, noise-xx
prefix = "p2p-room/1/" for permit, charter, history, profile-photo, wall-gallery, soundboard, hub-file, hub-package, video
input(label, raw) = ASCII(prefix) || ASCII(label) || 0x00 || raw
sig = Ed25519.Sign(private_key, input(label, raw))
```

Do not reserialize the JSON before verification. A receiver MUST apply the encoded and decoded size limits, reject duplicate properties, require a valid signature with the expected key, then validate the decoded fields and permissions. For self-contained invitations the server key must be inspected first. Verification shows consistency with that key. Authenticating the inviter still requires a trusted delivery channel or an out-of-band fingerprint check.

| Label | Signer | Raw value | Maximum bytes |
| --- | --- | --- | ---: |
| `invite` | Server owner | Offer JSON | 920 |
| `permit` | Server owner | Permit JSON | 512 |
| `charter` | Server owner | Charter JSON | 32,768 |
| `route` | Subject device | Address advertisement JSON | 512 |
| `history` | Authorized device | Note JSON | 7,168 |
| `profile-photo` | Author device | PhotoUpdate JSON | 384 |
| `server-image` | Server owner | [ServerPicture](sessions.md#optional-server-image) JSON | 13,312 |
| `wall-gallery` | Server owner | [WallGallery](wall.md) JSON | 8,192 |
| `hub-file` | Publishing device | [HubListing](hub.md#signed-catalog) JSON | 2,048 |
| `hub-package` | Publishing device | [HubPackage](hub.md#packages) JSON | 4,096 |
| `soundboard` | Uploader, category creator or server owner | [SoundUpdate](sessions.md#optional-soundboard) JSON | 1,024 or 23,552 with a photo |
| `noise-xx` | Either endpoint | Its fresh Noise static public key for this connection | 32 |
| `video` | Streaming device | SHA-256 of the server key and protected packet | 32 |

The JSON rows use envelopes. Noise proofs and video signatures cover binary values. [Queued group messages and receipts](chat.md#optional-group-delivery) use separate per-recipient tags. Stable document domains keep the owner's signed grants and historical content verifiable when an author is offline. The only valid live route and invitation domains are the new ones. Unknown operation names, duplicate keys, inconsistent lengths, malformed JSON, wrong domains and unrecognized protocol versions MUST be rejected. Send the fields defined in this draft, including explicit `null` where the grammar permits it. Each JSON entity is independently length-delimited by its enclosing frame or envelope.

## Identifiers and authority

The server identifier is its owner's public key. The owner uses this dedicated key for its own device on that server. Each other endpoint generates an independent device key. Authentication, routing, signatures and bans MUST use full keys.

A short ID is needed for media selection and display. It is `1` for the owner. Otherwise compute `max(2, BE32(SHA256(raw_device_key)[0:4]))`. Reject a different device with the same short ID as a retained contact or the local device. Never treat the short ID or profile name as a credential. The same device SHOULD keep its key and increment its route counter across launches.

For a local identity comparison, lexicographically sort the two raw device public keys as `a,b`. Compute `SHA256(ASCII("p2p-room/2/verification") || 0x00 || raw_server_key || a || b)`. Display all 64 uppercase hexadecimal digits in eight groups of eight separated by single spaces. The comparison should use another authenticated channel. A profile name, short ID or partial match is insufficient.

## Frame classes

Every application frame includes its one-byte class. Lengths below include that byte and exclude transport framing.

| Class | Body | Total bound |
| ---: | --- | ---: |
| 0 | UTF-8 JSON object with a `t` discriminator | 2–131,072 bytes |
| 1 | Small binary Opus packet | 30–429 bytes under the audio grammar, transport ceiling 448 |
| 2 | Signed and encrypted AVC frame | 142–2,097,344 bytes before inner validation |

Apply bounds before allocation and authenticate the link before parsing messages. The frame class is part of the protected payload on all transports. Local GUI actions such as removing a member, saving a file or issuing a grant are never remote procedure calls.

Standards used here include [Ed25519](https://www.rfc-editor.org/rfc/rfc8032), [base64url](https://www.rfc-editor.org/rfc/rfc4648#section-5) and [JSON](https://www.rfc-editor.org/rfc/rfc8259).

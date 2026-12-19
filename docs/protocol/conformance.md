# Implementation and verification

There is no protocol-name registry or public service to sign up for. Draft 1 uses the literal ALPN and domain labels from this specification. The version identifies **all** encodings, membership and media semantics. There is no automatic negotiation or transparent downgrade to legacy calls. A breaking change needs new invitation and recovery prefixes, ALPN and signature domains.

## Compatibility checklist

A client should publish the profiles and features it implements. For example, the [Python examples](../../examples/python/README.md) support draft 1, isolated outgoing links, scoped enrollment, private contact discovery, reconnection without the owner, text history, voice and direct video using a known media sample. A fully participating client must listen or expose a reachable endpoint, authenticate both directions, preserve its identity, exchange contacts, handle owner-independent reconnect, synchronize allowed channels and enforce every media permission it advertises.

| Situation | Expected behavior |
| --- | --- |
| Invalid signature or destination | Stop before enrollment. Never send the token to a different endpoint. |
| Link without an approved membership | No presence, chat, history or media. |
| Idle or roster extension absent | Reply to pings normally. Send neither extension operation. |
| No soundboard offer or only a pong | Do not send sound operations. Other features continue. |
| No `dTwal001` offer or only a pong | Leave private channel backgrounds intact. Send no `wall` operations. |
| [Server backgrounds](wall.md) enabled | Confine proposals to owner and submitter. Verify the owner's current signed catalog before serving approved files. |
| Base soundboard offer without the second offer | Direct updates, downloads and previews work. Send no cache hints, helper requests or call triggers. |
| Second offer without a third ping, or only a third pong | Keep the 1.19 operations. Send no `sound_shared`, `sound_cancel` or `sound_miss`. |
| First connection with the author offline | Accept a relayed record only with independently verified access, owner-signed grant and exact author signature. The new grant creates no contact. |
| An author without bytes returns | Retry a matching miss through another authorized holder. Restore the author's original only for the same signed slot. |
| Cache scan, write failure or opt-out | Suppress corrupt, uncommitted or withdrawn copies. A cleared cache stays clear until explicitly fetched or a fresh download session. |
| Repeated, out-of-order or corrupt chunks | Ignore unrelated request IDs. Discard invalid active responses and start a fresh request with a different eligible source. |
| A helper offers a signed clip with its author offline | Validate all three grants, the original signature and exact revision. Changing source resets the request and offset. |
| Sharing stops or a participant loses access | Stop serving third-party copies. A withdrawal is distinct from the author's signed deletion. |
| Trigger without a local clip, from another room, or without broadcast permission | No playback or automatic download due to the event. A private preview produces no trigger. |
| Three rapid triggers of the same clip by A, one by B, then A pauses | Keep three independent positions for A. B continues playing. Only a matching resume by A restarts the three paused positions. A new play always starts at the beginning. |
| Pause or resume without an existing play, or across a channel switch | Ignore it. Only send controls to peers that negotiated `dTsnd003`. |
| A muted participant triggers another member's clip | Attribute it to the actor. Ignore that action while preserving speech and the same clip from other participants. |
| Owner tries to delete a guest's sound, or a slot is replayed after removal | Only the author's signed later revision can update that slot. |
| Switch sounds during a download or pause | The earlier recording cannot start or resume. Require matching, contiguous chunks and a verified digest. |
| Valid clip at 2,880,000 frames or one frame over | Allow the first. Reject the second before allocating payload space. |
| No photo offer or only a pong | Keep the standard avatar. Never send photo operations. |
| Another server, wrong author or altered image | Reject before display or caching. |
| Newer photo followed by removal and replay | Retain the removal, including across restart. |
| Automatic downloads disabled | Accept valid version changes without requesting image bytes. |
| Direct photo offer only, or a cache pong without a cache ping | Continue direct exchange. Send no cached records or data. |
| Author offline, helper and recipient hold overlapping grants | Accept the original signed version and verify requested bytes from the helper. |
| Unknown author grant, revoked member or disjoint channel | Neither serve nor accept a cached copy. A roster entry alone grants no access. |
| Helper stops sharing | Cancel queued cache responses. Try a different eligible source when available. |
| Unauthorized roster or duplicate identity | Reject the update before applying any entries. |
| Peer leaves or owner becomes unreachable | Keep authorized labels, discard stale live status and close unavailable direct chats. |
| Scoped grant | Include only authorized descriptors and traffic. Filter peer exchange before selection. |
| Expired, revoked or spent invitation | Reject enrollment, except an unexpired retry bound to the same key. |
| New member without a reachable owner | Keep the request pending only for the bounded timeout. |
| Owner loss during a call | Preserve other links, media, active permits and state. Recompute coordination locally. |
| Relay-only client | Bind no direct IP sockets, advertise no IP candidates, exchange media and control with a default peer over a relay, and keep the remaining links relayed when the owner departs. |
| Concurrent dials | Converge to one connection using full key order. |
| Old signed catalog arrives | Ignore the rollback. Merge only matching descriptors at the same revision. |
| Removed device returns | Refuse traffic on peers that know the revocation. Announce the new seal. |
| Viewer leaves | Rotate keys and stop distributing new content to the viewer. |
| Helper stalls, stops consenting or reaches its cap | Stop forwarding, request fallback and replan delivery. |
| Selected direct path fails | When a working backup exists, migrate within the authenticated connection. Verify that voice, control and video recover. |
| Private relay deployment | Configure trust locally before starting. Reject unknown hints. Never import trust settings from the wire. |
| Public relay unavailable | Retry with backoff. Inform the user about connectivity. Never silently switch policy. |
| No reachable cached peer | Offer a signed recovery exchange between existing members. |
| Recording disabled | Retain only necessary live session state. No diagnostic history or upload. |

Clients must bound queued bytes **and** packet counts. Preserve capacity for audio and control even during video bursts. Discard excess media under pressure. On control backpressure prefer disconnect and resumable synchronization to partial acceptance. The reference rate budget per active link is 500 units replenished about once a second. Audio and video cost one unit. Control costs `3 + floor(frame_bytes / 1024)`. Readers must continue to reject data outside the current authorization.

The following local limits describe the Rust reference. They do not require negotiation. Let `V = 2,097,344` be the maximum protected video frame length and `A = 448` the transport limit for audio.

| Queue | Outbound per link | Inbound across the device |
| --- | --- | --- |
| Control | 96 slots, `V/2 − 17A` bytes | `2V − 768A` bytes |
| Audio | 16 slots, `17A` bytes including one in flight | `768A` bytes |
| Video | 4 slots, `2V` bytes | `8V` bytes |

The inbound event queue holds 768 events, including connection events. Before enqueueing a media packet, the reader checks the approximate queue depth. It discards new video at 576 pending events and new audio at 704. Each class has its own memory budget. Invalid frames are still rejected. The sender and receiver apply their limits independently. For an executable example run `cargo test --locked -p peer-rooms --lib transport::links`.

## Reproducing the conformance set

Use [vectors.json](../../mesh/tests/vectors.json) as a cross-language fixture. Every private value is synthetic and public. Each seed in this table consists of **32 repetitions of a single byte**.

| Repeated byte | Test purpose |
| --- | --- |
| `01` | Owner Ed25519 seed |
| `02` | Joining device Ed25519 seed |
| `03` | Invitation token |
| `04` | ChaCha20-Poly1305 video key |
| `05` | Initiator's Noise X25519 test private key |
| `06` | Responder's Noise X25519 test private key |

The `noise` record strings include their 16-bit lengths. `handshake_hash` is the raw final 32-byte value encoded as base64url. The control array contains independent examples, including both acceptance and refusal. It is not an ordered transcript. The `voice` and `video` values include their frame classes. The decoded keyframe consists of the bytes in `flv_init` followed by `flv_frame`.

A compatible verifier can first compare the public keys, then the handshake transcript and both identity proofs, then decrypt the enrollment record. Validate the catalog and message fingerprint next. Decode the audio as 480 signed mono samples. Authenticate the protected packet as the device, decrypt the video with the assignment key and compare both FLV objects. Do not guess missing fields from Rust enum ordinals.

From the repository root run the following. Python tests use a virtual environment with the dependencies in `examples/python/requirements.txt` and `jsonschema` 4.

```sh
cargo test --locked -p peer-rooms
cargo build --locked -p peer-rooms --example echo --example media_echo --example handover
python examples/python/interop.py
python examples/python/media.py
python examples/python/handover.py
python examples/python/vectors.py
python scripts/protocol_schema.py
python scripts/test_protocol_schema.py
```

The tests above use synthetic data and local endpoints. The following command explicitly opts into public network tests with temporary keys and synthetic media. It covers direct-capable Internet connections, two endpoints without direct IP transports, a call with a single relay-only member, multi-party continuity, and both kinds of voluntary helper.

```sh
cargo test --locked -p peer-rooms -- --ignored --test-threads=1
```

The independent [JSON Schema](schema.json) describes object structures. To validate a decoded signed body use the corresponding definition in `$defs`. Signature validity, route policy, UTF-8 **byte** limits, monotonic counters, cross-field constraints and live authorization must be checked in application code.

## Security boundaries

- Protect device keys with authenticated storage appropriate to the local account. Use atomic replacement, prevent two writers and treat snapshots as secrets. Never send them in an invitation, recovery message, report or support attachment.
- A local operator with access to the running account can read the application's data. An authorized participant can record received content, redistribute an invitation, misreport bandwidth or omit deliveries. A compromised owner can sign competing histories of permissions. The draft has no quorum, global audit log or recovery authority.
- Partitioned peers can continue using their last verified permissions. No revocation is instantaneous across an unreachable partition. A participant can retain earlier plaintext and keys. Rotation controls future distribution by cooperating senders.
- The Internet profile may reveal network addresses to the participants and to relay infrastructure. The isolated profile requires an already routable private IPv4 path. Operating-system service traffic and a third-party overlay network are outside its scope.
- The room is a small group. Direct audio has quadratic aggregate fanout. A relay can add latency or cap throughput. A source may still have to upload a full copy per viewer. Time estimates use unsynchronized clocks and cannot establish exact glass-to-glass latency.
- Standard primitives and independent fixtures help interoperability. This experimental construction has not received an independent security audit. It does not claim MLS or SFrame compatibility, resistance to traffic analysis or protection after device compromise.

Diagnostic recording is a local client feature. **No diagnostics message exists on the wire.** A separate client does not need to implement it to participate. Use fresh random recording IDs and avoid server keys, contact cards, addresses, device names, credentials, content or absolute session timestamps in any optional export.

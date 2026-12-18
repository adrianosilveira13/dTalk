# Real-time media

The encrypted transport carries media only after link authorization. A receiver must bind every packet to a permitted remote key, the current voice channel and the latest compatible presence. Ignore media from stale rooms or inactive streams. Ordinary text selection does not change voice membership.

## Voice and program sound

All multi-byte header fields below use network byte order. Each class 1 frame contains one 10 ms Opus packet. Both mono voice and stereo program sound use 48,000 samples per second per channel. Each packet represents 480 samples per channel. The reference encoder uses restricted low delay with 48 kbit/s mono and 144 kbit/s stereo. Receivers must validate duration and support 1–400 payload bytes.

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 1 | `0x01` |
| 1 | 4 | Voice room ID |
| 5 | 8 | Stream, zero for the microphone and the nonzero live stream ID for program audio |
| 13 | 8 | Positive sequence |
| 21 | 8 | Send time in Unix milliseconds |
| 29 | 1–400 | Raw Opus packet, no Ogg wrapper |

Transmit only to directly linked members in the same voice room who have not deafened themselves. A microphone sender must be unmuted and not deafened. Program sound requires a matching active broadcast with `audio=true` and a recipient subscribed to that specific publisher and stream. Never send either class of audio through another application participant. A non-viewing video helper can still hear the regular group conversation if it participates in voice.

Maintain separate monotonic sequence spaces for voice and program sound. The reference encoder starts each at one and increments only when there are recipients. On receive, use the authenticated sender, channel, stream and sequence to discard duplicates or late packets. Bound jitter buffers. Treat extended silence, a stream switch or a reconnect as a discontinuity. See [RFC 6716](https://www.rfc-editor.org/rfc/rfc6716) for Opus.

### Reference audio playout

The reference client validates Opus packet duration before advancing its sequence window. It plays an in-order block immediately. On QUIC only, if the next block is one or two positions ahead of the expected sequence, it normally waits up to 12 ms from the arrival of the earliest held packet. When a block is inserted ahead of a buffered successor on this track, remember that local arrival for two seconds. During that period the deadline is 22 ms from the earliest held arrival. A track reset clears this memory. These values tune the reference decoder and do not affect the wire format. The queue holds at most two early blocks plus the newly arrived one per authenticated link and audio class. Flush sorted contiguous blocks as soon as the gap closes. A larger gap or expired timer releases the lowest available sequence. The ordered TCP profile skips this wait.

When consecutive arrival and send intervals are below 500 ms, the decoder may conceal up to two missing blocks per gap using Opus packet loss concealment. Discard late copies. Drop queued audio and clear affected codec state on loss of permission, mute, departure or a change of channel. Never count a reconstructed block as a received block. Timing choices are receiver-local and need no signaling.

## Active broadcast

Each participant can publish one screen and independently select one other screen in the same voice channel. Every authenticated publisher has a separate delivery tree and key schedule. See [screen selection](sessions.md). Start by publishing a new presence with `live` set to a Broadcast object. Choose a fresh nonzero random stream ID and set `user` to the sender's short ID. The flag `audio` announces program sound. `demo` distinguishes a generated test scene. `since` is the original start time in Unix milliseconds.

The supported heights are 720, 1080 and 1440. Width is 16×height/9. Frame rate is 30 or 60. The reference planner reserves the following decimal Mbit/s per video copy. These are scheduling budgets, not packet size limits.

| Height | 30 fps | 60 fps |
| ---: | ---: | ---: |
| 720 | 5 | 8 |
| 1080 | 12 | 18 |
| 1440 | 21 | 32 |

Supporting endpoints keep concurrent broadcasts, including after partition repair. The authenticated origin disambiguates equal stream numbers. Withdraw the prior receive plan, buffered ciphertext, decoding state and forwarding assignments on a selection change before taking on the next stream. Only an explicit community blind volunteer can help with no selection. For that case the reference implementation chooses the minimum numeric `(user, stream)` among remote broadcasts. To change formats use a new stream ID. To stop, publish `live=null` and retire the plan. Only the authenticated server owner may send `{"t":"cut","stream":u64}` to stop that stream. A recipient must check the ID against its own current broadcast. A sender going offline ends its stream.

## Delivery plans

```text
{"t":"plan","assignment":Assignment}
{"t":"fallback","stream":u64,"epoch":u64}

Assignment {
  room:id, stream:u64, epoch:u64, first_seq:u64, via:key,
  forward:[key], secret:b64|null
}
```

The origin sends an individual plan to each participant involved in delivery, over that participant's authenticated link. It generates an independent 32-byte random content key and a positive random epoch whenever the delivery tree changes. This includes a viewer leaving, a newly authorized viewer, or replacement of a helper. A new key must never be sent to a removed participant. Only watchers receive `secret`. A non-viewing helper receives `null`. `first_seq` is the next sequence to be sealed, starting at one and increasing across key changes within the same stream.

Validate the origin, active stream, room, epoch, first sequence, watchers and local consent. Reject an assignment that gives a secret to a non-viewer or fails to provide one to a viewer. `via` is the **immediate sender** of protected frames on the receiving connection. There may be at most one intermediate between source and viewer.

| Role | `via` | `forward` | `secret` |
| --- | --- | --- | --- |
| Direct viewer | Origin | Empty | 32 bytes |
| Viewer using a helper | Helper | Empty | 32 bytes |
| Watching helper | Origin | 1–3 distinct viewers | 32 bytes |
| Non-viewing helper | Origin | 1–3 distinct viewers | null |

Every neighbor must be active, in the same voice channel and authorized for that room. A helper must have direct application links to its assigned watchers. Forbid self, cycles and return to the origin. Isolated mode permits only direct viewers. A hybrid helper must be a viewer that opts in. Community mode also permits a device with explicit `blind` consent to help while not watching. All devices can always refuse to upload for others.

The planner can choose direct delivery for every watcher. The reference implementation estimates capacity as `min(3, floor(mbps / reserved_rate))` per willing device. Prefer helpers that can cover the most viewers, including themselves. A non-viewer needs capacity for at least two watchers to reduce source traffic. Prefer leaf viewers with less forwarding capacity. Among equally eligible viewers, the reference planner retains existing helper paths to avoid unnecessary route changes while deltas are in flight. Recalculate eligibility on every change. Policy and local budgets take precedence over optimization.

The reference helper stops accepting new work when the remaining byte quota is at most the smaller of 250 ms at its advertised rate ceiling and one sixteenth of the session quota. It advertises `help="never"` to leave headroom for an orderly handover. Frames already in flight remain subject to the full per-copy quota and rate checks. An explicit opt-out must stop forwarding immediately. A client may adopt a different reserve.

For a temporary change in capacity, update `presence`. The Manga desktop advertises the Mbps available for whole copies in this membership, withdrawing the offer when none fit. The origin recalculates the plan and can use the helper again as capacity recovers. The percentage, the measured capacity of the PC and the user's choice to remove the speed limit stay local. An uncapped PC still advertises a finite offer for each room.

For a failed assignment, send `fallback` to the origin. The standalone reference helper also uses this signal when its local budget runs out. A viewer missing its helper or receiving no protected frame via that helper for about 1.6 seconds can request fallback. The origin checks the request against the current epoch and the requester's own assignment, excludes the failed helper for the current stream, then plans again with a fresh key. Voice continues independently. A viewer may have to wait for a keyframe.

## Protected video frame

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 1 | `0x02` |
| 1 | 4 | Voice room ID |
| 5 | 8 | Live stream ID |
| 13 | 8 | Key epoch |
| 21 | 8 | Positive stream sequence |
| 29 | 8 | Send time in Unix milliseconds |
| 37 | Variable | Ciphertext followed by 16-byte Poly1305 tag |
| Last 64 | 64 | Ed25519 signature of the origin |

```text
clear = keyframe_flag_u8 || BE32(init_length) || init || frame
header = first 37 bytes
nonce = 0x00000000 || BE64(sequence)
sealed = ChaCha20Poly1305.Seal(secret, nonce, clear, aad=header)
signed_hash = SHA256(raw_server_key || header || sealed)
signature = Ed25519.Sign(origin_private_key, input("video", signed_hash))
wire = header || sealed || signature
```

Use [IETF ChaCha20-Poly1305](https://www.rfc-editor.org/rfc/rfc8439) with the 12-byte nonce above. Never repeat a nonce with the same key. Terminate the stream before a sequence wraps. The signature authenticates the origin even to helpers without a key and prevents other holders of a content key from forging source packets.

Check class, length, authenticated incoming neighbor, channel, active origin, stream, epoch and freshness. Validate the origin signature before forwarding or decrypting. An eligible helper forwards the exact same bytes on its assigned authorized links, subject to budget. It must never re-seal, change the header or forward to an arbitrary address.

The video stream can also overtake the control stream. A client MAY briefly retain authenticated ciphertext that arrives ahead of its assignment, only for an already active, assigned stream. Never infer authorization from that ciphertext. The reference accepts it only from the current upstream peer or the origin on an authorized link in the same voice channel, with a valid origin signature, a different nonzero epoch, a sequence at or above the current `first_seq` and above the last accepted sequence. A queue holds at most eight packets totaling at most 2,097,344 bytes and expires each packet after 125 ms. The receiving state is discarded on a change of publisher, room, stream or viewing status.

Do not advance sequence state, decrypt or relay an unassigned frame. After validating a new assignment, release matching packets in sequence order only if the incoming link instance, immediate peer, epoch, stream, room, permissions and sequence bounds still match. Apply ordinary signature, consent and budget checks again. Discard duplicates, expired packets and packets excluded by the new assignment. A client may drop early packets instead and recover at the next keyframe.

Process sequences in ascending order. Once a gap is detected require the next keyframe before displaying more deltas. Control can overtake video. A client may drop all frames from earlier epochs. A client that supports a brief overlap must enforce all of the following rules.

- Keep at most one preceding assignment, for the same origin, room, stream and viewing status. Forget it after 250 ms at the latest or when accepting the first frame of the new epoch, whichever comes first. Consecutive assignments with the same `first_seq` indicate that the intermediate epoch contains no frames. In this case retain only the preceding nonempty epoch, without extending its original deadline. Intersect the forwarding lists across **every** intermediate assignment too. Ignore an assignment reusing the current epoch, decreasing `first_seq` or starting at or before the last accepted sequence.
- Require the previous epoch, previous incoming neighbor and a sequence at least the previous `first_seq`, below the new `first_seq` and strictly above the last accepted sequence. Verify the origin signature.
- A continuing viewer can retain the previous secret for local decoding within this interval. A blind helper never holds either key.
- A continuing helper may forward unchanged old ciphertext **only to the intersection** of the previous and current forwarding lists. Check active membership, authorization, current viewing status, helper consent and budget again for every copy. A new viewer must never receive an older frame. A departed or blocked viewer must immediately stop receiving copies. Never forward to a different next hop during this overlap.

If one viewer becomes ineligible, stop that copy independently. Continue to serve other eligible viewers within budget. The reference helper allows 250 ms for a plan update after a departure before requesting fallback. Loss of consent or exhaustion of the hard quota always stops forwarding immediately.

### H.264 inside FLV

The plaintext flag is 1 for a keyframe and 0 for a delta. Require `len(init) + len(frame) + 17 ≤ 2097152`. A delta must have zero initialization bytes. Every keyframe carries a complete video-only FLV prefix and decoder configuration in 33–65,536 bytes. The prefix starts with these 13 bytes.

```text
46 4c 56 01 01 00 00 00 09 00 00 00 00
```

Follow with complete optional metadata tags of type 18 and an AVC sequence header in a type 9 tag with CodecID 7 and AVCPacketType 0. The AVC configuration contains the SPS and PPS. Do not put audio tags in this stream.

The `frame` is exactly one complete type 9 FLV tag, at least 20 bytes, containing AVC with CodecID 7 and AVCPacketType 1. The high nibble of tag byte 11 is 1 for a keyframe and 2 for a normal inter frame. Byte 12 is the AVC packet type. Use length-prefixed H.264 NAL units matching the decoder configuration. Prefer low-delay encoding with no B frames and a keyframe at least once per second.

Every tag includes the 11-byte FLV tag header and a four-byte trailing PreviousTagSize. The 24-bit unsigned data size at offsets 1–3 plus 15 must equal the complete tag length. The trailing big-endian value must equal the tag length minus four. Check every embedded tag before sending media to the decoder. Constrain decoder resolution, resources and process privileges independently. A valid signature does not make a bitstream safe.

Reinitialize the video decoder with `init || frame` on a new stream or after a discontinuity. For continuous playback append only the tag to that stream. See the [test vectors](../../mesh/tests/vectors.json) for a real 1280×720 keyframe and its complete encrypted representation.

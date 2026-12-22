# Discovery and sessions

## State machine

The transport has authenticated a device key. The application still has to authorize that key. In the table, the operation name is the value of the JSON `t` field. All other fields appear at the top level of the same object.

| Local state | Incoming operation | Required behavior |
| --- | --- | --- |
| New outgoing | `grant` or `refuse` | Complete or abort [enrollment](admission.md) |
| Waiting for peer, inbound | `enroll {token}` | Only a reachable owner may issue a grant. Accept this operation once. Keep waiting for `hello` on success. |
| Waiting for peer, inbound | `hello {card:Card}` | Verify both signatures, authority, key binding, scope and capacity. Reply `welcome {card:Card}` with this device's card. |
| Waiting for peer, outbound | `welcome {card:Card}` | Apply the same checks and enter the active state. |
| Waiting for peer, outbound | `directory {catalog:Catalog}` | A peer may announce a revocation with empty entries. Check the signed seal and close. |
| Active | `directory {catalog:Catalog}` | Apply a valid update according to the revision rules. |
| Active | Presence, discovery, history, direct, keepalive and media control | Validate authorization at dispatch time, including every replayed or forwarded object. |
| Any | Transport closure or timeout | Remove the link and volatile media state. Retain verified durable contacts and permitted histories. |

A returning initiator sends `{"t":"hello","card":Card}` immediately on the authenticated link. The responder's first successful reply is `welcome`. Never treat a transport handshake, `grant` or `peers` advertisement as an active member. Reject unexpected state transitions. Ignore pre-admission media. On simultaneous connections for the same peer keep the one **dialed by the lexicographically smaller raw public key**. If a single link exists, either direction works. The reference client resolves crossing Hellos before accepting the losing connection. A late transport opening does not start another Hello on an already active link. This keeps the first direct message and negotiated file capabilities on the same session.

After admission each side sends an authorized `directory`, its `presence`, one `have` per shared channel and a `find` targeting its own full key. It may announce the newly verified card to other compatible active peers. Handle unrelated control objects between requests and responses. The protocol has no dependency on an ordering across different links.

## Presence

```text
{"t":"presence","state":Presence}

Presence {
  profile:profile, room:id, mic:boolean, deaf:boolean, watching:boolean,
  help:"never"|"viewing"|"blind", mbps:u32, live:Broadcast|null,
  screen?:{user:u32, stream:u64}
}
Broadcast {
  user:u32, quality:{height:u16,fps:u8}, audio:boolean,
  demo:boolean, since:ms, stream:u64
}
```

A device can be in one voice channel at a time. It may read a different channel's text while remaining there. Room zero means no voice membership. In room zero set `mic` and `watching` to false and `live` to null. Start a room transition with `mic=false`. Advertise `mic=true` only when local capture is enabled and the device is not deafened. Manga 1.17.0 enables capture by default once the local engine confirms the requested voice join. Text navigation, refocusing a call and remote presence changes never enable it. The reference client joins with `watching=false` and no selected screen. Publishing a screen and subscribing to another publisher are independent actions.

### Optional screen selection

After authenticated admission, an endpoint that supports the extension sends a `ping` with the unsigned big-endian value of the eight ASCII bytes `dTview01`. Both sides answer pings normally. Only receipt of the offer **ping** enables sending the optional field to that peer. A pong cannot enable it. Send a fresh presence on negotiation. Forget the capability when the link closes. Older strict parsers continue to receive the original grammar.

Between supporting endpoints, include `screen` exactly when `watching=true`. Both fields inside the object are positive. The pair names another current publisher and its stream in this voice room. Omit the object to unsubscribe. Match both identifiers before planning or sending video or program audio. A missing publisher, room change or explicit stop clears the local selection. A continuous encoder replacement follows the same presenter. A later broadcast requires a fresh choice.

When sending to an older endpoint, omit `screen`, suppress forwarding offers and set the bare watching flag only for the selected publisher. A legacy viewer can receive the lowest numeric `(user, stream)` from the set it can see. Its boolean cannot authorize access to every stream. New senders do not assign forwarding to legacy viewers. Withhold a new live announcement until the older endpoint reports its presence. While it is publishing, keep the outgoing live field null for that endpoint to avoid triggering its single-publisher conflict resolution. Advertise the ongoing stream to it once it stops publishing.

A nonzero room must be a known voice channel allowed to both endpoints. If the recipient cannot see the room, substitute room zero and remove mic, watching, screen, live, assistance and rate information. Only send the public profile and deafened flag in the otherwise idle presence. Do not disclose screen titles or capture devices.

Help is the device's current maximum offer. A helper may refuse any assignment. Set `mbps` to zero when disabled. Otherwise it is at most 200 decimal megabits per second for **forwarding**. It does not cap normal voice, the device's own broadcast or transport overhead. Validate the stream against the [media rules](media.md). The sender's short ID must match `user`. An invalid or stale presence must never authorize media.

### Optional server image

After authentication, send a standard ping with the unsigned big-endian value of the eight ASCII bytes `dTsrv001`. A received ping enables the extension for that link only. Answer it with an ordinary pong. A pong alone never enables the extension.

A supporting member with a verified image sends it after the directory on that ordered link. Keep the original charter and its numeric fallback icon unchanged for compatibility. A member who only obtains the image later may forward it to other supporting peers in the same server. Send neither the original file nor its metadata.

```text
{"t":"server_image","proof":Envelope}
ServerPicture = {"charter_signature":string,"image":string}
```

The owner signs the 13,312-byte maximum ServerPicture under the [server-image domain](encoding.md). Require `charter_signature` to equal the exact signature string of the current verified charter. The image consists of 48 × 48 row-major RGBA8 pixels with straight alpha encoded in unpadded base64url (12,288 characters). Accept at most one verified image per revision. A new charter clears the old image and shows the standard icon until a matching proof arrives. The owner re-signs a retained image when changing any part of the charter. To revert to a built-in icon, publish a new revision without an image. Discard mismatched or late image proofs.

### Optional member list and idle status

Both endpoints can send a normal ping with the unsigned big-endian value of the eight ASCII bytes `dTlist01` after authentication. Reply with a normal pong. Only a received **ping** with that value enables these two operations on the current link. Never infer support from a pong, a version string or a previous connection. Peers without the extension continue to exchange the original presence objects.

```text
{"t":"away","away":bool}
{"t":"roster","members":[Listing, ...]}
Listing = {"device":Key,"scope":u32,"profile":Profile,"status":"online"|"away"|"offline"}
```

Send the local idle flag on negotiation and when it changes. It applies only to the authenticated sender. Manga samples the Windows session once per second, including while minimized, and sets the flag after five minutes without keyboard or pointer activity. Activity in another application clears the flag. The message contains no input event, active window, timestamp or application name. Voice, media and direct message permissions are unchanged.

Only the authenticated owner may send the display list. Filter to retained members still allowed by the current charter whose grants overlap the recipient’s. Exclude the owner and recipient, each already known to the other. Send at most 95 entries. On a new connection the list starts empty. The owner sends a nonempty initial list and coalesces subsequent changes to at most one update per second. An empty update clears the previous list. Never attach routes, proofs, invite tokens, private conversations or photos.

Validate the whole list before applying it. Reject missing negotiation, an unexpected sender, duplicate short IDs, banned devices, invalid profiles, incompatible or changed scopes and excessive counts. A name is an untrusted label. A list entry grants no access, creates no address card and cannot open a private conversation. Direct presence takes priority over an owner’s report. Dropping the owner link discards its live status reports. A client can retain names and standard avatars locally for offline display, subject to revocation and channel removal. Recompute live status on every connection and never restore it from disk. Clients with older owners can display only members already known to them.

### Optional direct profile photos

On each authenticated link, peers supporting photos send a normal `ping` with nonce `7229526899774468145` (the eight ASCII bytes `dTpic001`, interpreted as unsigned big-endian). Reply with a normal `pong`. Only receiving this **ping** enables photo operations on that link. A pong, an earlier session or the member list offer is insufficient. Keep the standard avatar in presence, history and member lists.

```text
{"t":"photo_update","update":Envelope}
{"t":"photo_get","version":u64}
{"t":"photo_data","version":u64,"png":b64}
PhotoUpdate = {"server":key,"device":key,"version":u64,"photo":{"png":hash}|"removed"}
```

* **Publish.** Only the author can announce or serve their own thumbnail to a connected member with overlapping permissions under the current charter. Use the [signed envelope](encoding.md#signed-values) with label `profile-photo` over at most 384 bytes of PhotoUpdate JSON. The digest covers the exact PNG bytes. Each version must be positive, strictly increasing per server and author, and durable before announcement. Never wrap it. Announce the current choice on negotiation and after a change. Withdrawing a previous photo requires a newer signed `"removed"` update.
* **Verify.** Require the authenticated sender's signature, matching server and device keys and current membership. Retain only the latest verified record for that pair, including a removal. Ignore older versions. An equal version must have the same choice and digest. Hide the previous image when the digest changes or the author removes it. Never derive authority from a display name, short ID or a cached file.
* **Download.** Look for verified bytes in the same server's cache first. If automatic downloads are enabled, request a missing current version directly from its author after an announcement. The author may answer only for its current shared version on that link. Ignore unsolicited or obsolete responses, including responses received after disabling downloads. Match the version and SHA-256 before decoding. Keep one request outstanding per author and coalesce replies. Manga spaces requests and replies by at least 650 ms per direction per link.
* **Decode.** Limit the encoded string to 98,304 characters and the PNG to 73,728 bytes. Require a non-interlaced 128 × 128 RGBA8 image, standard compression and filter methods, valid checksums, one IHDR, consecutive IDAT chunks and a final IEND. Reject ancillary chunks, animations and trailing data. Bound memory while decoding. Never execute a file or follow a URL.
* **Display.** Use the standard avatar while bytes are missing or invalid. A verified local copy can remain visible while the author is offline. On a direct-only link never forward another member’s image or update. Drop references when authorization ends. Withdrawing a photo updates reachable peers and cannot erase copies already made.

### Optional profile photo cache exchange

After receiving the direct photo offer, an implementation supporting cache exchange sends a second `ping` with nonce `7229526899774468146` (`dTpic002`). Receive both pings in order on the same authenticated connection before using the following operations. A pong alone grants no capability. Continue using the direct operations unchanged for the author's own photo.

```text
{"t":"photo_cached","author":key,"update":Envelope,"available":bool}
{"t":"photo_cache_get","author":key,"version":u64}
{"t":"photo_cache_data","author":key,"version":u64,"png":b64}
```

1. **Authorize each transfer.** Author, helper and recipient are distinct devices. Each endpoint must hold a verified server grant for the author. All three grants must be valid under the current charter for this server and overlap pairwise. A display list or a cached digest alone is insufficient. Ignore offers for unknown or revoked authors. Recheck scope before sending a queued reply and before accepting bytes.
2. **Announce.** A willing helper sends the author's original signed `profile-photo` envelope unchanged. Set `available=true` only when the helper has verified bytes matching this revision. Announce a newer signed removal or a replacement still awaiting bytes with `available=false`. Advertise availability again when bytes arrive. Never include a route, invitation or path.
3. **Validate.** Verify the envelope against `author` and the local server. Use a single latest revision across direct and cached sources. Reject conflicting equal versions and ignore stale versions. An equal matching offer can add a new source. Signed removals invalidate outstanding requests and superseded images even when downloads are disabled.
4. **Fetch.** Check the local scoped cache first. If downloads are enabled, prefer the direct author, then an available authorized helper. Request the positive version advertised on this link. Bind a response to the outstanding source, author and version, and apply the same SHA-256, size and PNG checks as direct downloads. Reject unsolicited bytes. A helper may reply only for its current advertised, verified version.
5. **Bound work.** Manga advertises at most one changed cache entry per 100 ms tick per link. Direct and cache operations share one outstanding download and one pending response per link, each direction paced at 650 ms. Coalesce downloads of the same hash. After five seconds without a response another source can take over. Retry the same source no sooner than 20 seconds after its attempt. Discard connection-local offers on disconnection. An eligible returning source can supply the pending image without a new author revision.
6. **Respect preferences.** Cache sharing and automatic downloading are independent. Turning off sharing cancels queued cache responses and suppresses further cache advertisements from that helper. Turning it back on advertises eligible revisions again. Neither action changes publication of the device's own image.

### Optional soundboard

Offer with a `ping` whose nonce is `7229530219800965169` (ASCII `dTsnd001`, big-endian). Require the peer's offer on each authenticated link. A `pong` alone never enables this extension. Check both current grants and require at least one common channel. Use these reliable control operations.

```text
{"t":"sound_update","update":Envelope}
{"t":"sound_edit","slot":u8,"revision":u64,"labels":SoundLabels}
{"t":"sound_get","slot":u8,"revision":u64,"request":u64}
{"t":"sound_chunk","request":u64,"offset":u32,"data":b64}

SoundUpdate = {"server":key,"author":key,"revision":u64,"change":Change}
Change = {"kind":"category","name":string}
       | {"kind":"rules","permissions":{"edit":bool,"broadcast":bool}}
       | {"kind":"slot","slot":u8,"sound":SoundTrack|null}
SoundTrack = {"labels":SoundLabels,"frames":u32,"hash":hash}
SoundLabels = {"name":string,"category":string,"icon":{"emoji":u8}|{"photo":b64}}
```

1. **Authority.** Only the signed author sends a `sound_update`. Verify the `soundboard` envelope with the link's device key. Check server and author. Allow up to 1,024 raw JSON bytes, or 23,552 for a sound with a photo. Revisions are positive and increase at the author. Keep the newest record per author and slot (0–127), category name or rules. Ignore old revisions and reject conflicting records at equal revisions. Keep the signed `null` deletion across restarts. Reusing a slot requires a higher revision. The owner cannot erase another device's recording.
2. **Labels.** Apply the name restrictions in [encoding](encoding.md). Collapse whitespace to single spaces and trim. Require 1–32 Unicode scalar values for sound names and 1–36 for categories. Compare categories after Unicode lowercasing. Reserve `Todos` for the combined view. Start with `Reações`, `Jogos` and `Efeitos`. Anyone can add new categories and sounds. Merge duplicate category names for display, including names referenced by sounds. Accept up to 128 category announcements per author, 512 per library and 512 active sounds per library. Capacity alone must never disconnect a peer.
3. **Icons.** A photo is exactly 64 × 64 pixels in row-major RGBA8, straight alpha, top row first. Emoji indices 0–15 select 🎧 🏆 👏 🥁 🔔 🚀 ✨ 🪙 📣 💜 ⚡ 🎮 🫧 🎯 💫 😂 in order. No source file, path or image metadata is needed.
4. **Editing.** Only the owner signs rules. Defaults are `edit=false` and `broadcast=true`. The latter controls members' access to the optional call action specified below. It has no effect on private previews. The owner can edit labels. With `edit=true` any member can edit labels. Check `sound_edit` against the uploader's current slot, revision and access rules. Only the uploader signs the new labels, retaining the recording's digest, length and authorship. A request cannot create or remove a sound.
5. **Transfer.** On a local preview or automatic preload, prefer a verified cached clip. Otherwise request the current slot and revision directly from its author with a fresh nonzero request ID. A newer selection supersedes the old request. Send 12,288 raw bytes per chunk except for the final remainder. Start at offset zero and require contiguous byte offsets. Discard replies for a different request, source or obsolete revision. Check the exact size, frame count, packet durations and SHA-256 of the complete clip before use. Manga abandons a stalled transfer after 12 seconds. Received updates and unsolicited chunks must never start playback.

A clip starts with the **little-endian** `u32` stereo PCM frame count (1–2,880,000 at 48 kHz). Follow with `ceil((frames + 312) / 960)` fixed 240-byte Opus packets of 20 ms each, encoded at 96 kbit/s CBR with stereo input. Zero-pad the tail, discard the first 312 decoded frames and keep exactly `frames`. The maximum clip size is 720,244 bytes including the header. Only the clip travels on the wire. Local decoders handle user-supplied containers.

#### Cached sounds and call effects

After receiving the base offer, offer the extra operations with a `ping` nonce of `7229530219800965170` (ASCII `dTsnd002`, big-endian). Use them only on an authenticated link that also received the peer's matching offer. A pong, an early extension offer or a base offer alone is insufficient. Manga 1.18.0 continues to exchange direct records and private previews. A peer without the base offer receives no soundboard operations.

```text
{"t":"sound_cached","author":key,"update":Envelope,"available":bool}
{"t":"sound_cache_get","author":key,"slot":u8,"revision":u64,"request":u64}
{"t":"sound_play","room":u32,"author":key,"slot":u8,"revision":u64}
```

1. **Scope.** To forward a third party's record or audio, check the current charter and the grants for the author, helper and recipient. Every pair must have overlapping access. Verify the author's grant through a contact or the optional proof described below. Recheck before serving chunks and on receipt. A digest, a roster entry or an announcement alone grants no access.
2. **Announcements.** A helper forwards the author's original signed record in `sound_cached`. Verify it with the author's key, server and revision rules above. Only a current non-empty slot can be available. The flag describes the helper's availability for that revision. A withdrawal leaves the signed record intact. A signed deletion still removes the slot. Ignore out-of-scope records. Neither metadata nor cached bytes trigger playback.
3. **Recovery.** Prefer a direct `sound_get` when the author is connected. Otherwise select an eligible helper advertising that exact revision and send `sound_cache_get` with a fresh nonzero request ID. Respond with the same contiguous `sound_chunk` format. Bind the request to one source. Discard partial bytes on a change of source and recheck length, frames and digest before accepting a copy. A private click takes priority over preloading. Turning off automatic downloading cancels an automatic request. Turning off sharing stops queued and active transfers of other users' clips. Local storage use remains subject to the recipient's cache policy.
4. **Call action.** Only an explicit user action sends `sound_play`. Use the authenticated link's sender as the actor and the author, slot and revision to identify the recording. Require current permission for the specified nonzero voice room, presence of both endpoints in that room, the current slot revision and either the owner as actor or `broadcast=true`. Check the author's scope for third-party sounds. Never forward the event. Ignore events for another room, missing clips, stale revisions or a deafened recipient. Never fetch audio to replay a missed event. Apply recipient-side actor mute and clip gain locally. Manga 1.20.0 gives each click an independent playback position with no cooldown. Concurrent plays of one revision share decoded samples. Ignore queued actions older than two seconds. The UI binds the command to the channel where the click occurred and drops the command if that channel has changed.

### Optional offline sound recovery

After receiving both earlier soundboard offers, send a `ping` with nonce `7229530219800965171` (ASCII `dTsnd003`, big-endian). Require the peer's matching ping on this same link after `dTsnd002`. An early ping or echoed nonce cannot enable these operations. Peers offering only `dTsnd002` continue using `sound_cached`, `sound_cache_get` and `sound_play` as in 1.19.0.

```text
{"t":"sound_shared","proof":Envelope,"update":Envelope,"available":bool}
{"t":"sound_miss","request":u64}
{"t":"sound_cancel","request":u64}
{"t":"sound_pause","room":u32,"author":key,"slot":u8,"revision":u64,"paused":bool}
```

**Playback controls.** A `sound_pause` uses the same actor and channel checks as `sound_play`. Take the actor only from the authenticated link. With `paused=true`, pause all existing plays by that actor of this exact sound revision in this room, including pending decodes. With `paused=false`, resume those pauses from their respective positions. A new `sound_play` starts from zero even if there are paused copies. Ignore absent or finished plays. Controls cannot cause a fetch or create a play. Never change a private preview or another actor's plays. Discard all affected cursors on departure, revocation, deletion or recipient mute. Manga 2.1.0 keeps at most one playback per actor and room. Every play replaces that actor’s previous cursor, even for a different sound or a paused playback. Apply the commands in reliable stream order. Older clients can still mix multiple plays.

1. **Author proof.** Use `sound_shared` for relayed records on a negotiated link. Verify `proof` as a `permit` envelope signed by this server's owner (maximum 512 raw bytes). Its device is the author. Verify `update` under that device's key as an ordinary `soundboard` record. Reject a mismatch with a known scope, a different server, a revoked grant, a record attributed to the helper or a failed pairwise access check. Retain only the original signed grant and record. A grant received this way cannot add a contact, reveal an address or establish online presence. Recheck it on restoration and after directory changes.
2. **Copies.** Resend current offers with proof when upgrading an active link. Preserve the signed author, revision, labels and deletion through every hop. A recipient may remember a bounded signature-only hint from a legacy peer pending independent verification of the exact record and grant. A helper can return a lost original to its author only against the identical signed slot already stored by that author. Save a recovered original under the author's own storage policy.
3. **Recovery.** Continue using `sound_get`, `sound_cache_get` and `sound_chunk`. If the requested revision cannot be served, return `sound_miss` with that nonzero request ID. A matching miss, invalid data, timeout, withdrawal or disconnect permits a retry from another eligible source with a fresh ID and empty buffer. Ignore stale messages and other sources. A `sound_cancel` stops only the sender's matching queued or active upload. A restored original may send its existing signed update again to indicate renewed availability.
4. **Scheduling.** Manga verifies indexed files before offering them and checks the bytes again on use. It advertises received audio after storage succeeds. It prioritizes explicit requests, rotates uploads between readers, defers chunks under queue pressure and budgets two chunks per 100 ms across links, reduced to one during voice calls. A download alone never plays a sound.

## Optional file hub

Offer [server file sharing](hub.md) with a `ping` nonce of `7229518155204276273` (ASCII `dThub001`, big-endian). Both devices must send the offer on the current authenticated link before using `hub`. A client that only supports chat attachments can continue to use them independently.

## Optional server backgrounds

Negotiate [the server gallery](wall.md) separately using the `dTwal002` ping on each authenticated link. Only the owner and submitter exchange private proposals. Any eligible member can relay the current owner-signed presentation and verified approved photos on this server.

## Private peer discovery

| Operation | Fields | Effect |
| --- | --- | --- |
| `find` | `target:key` | Request known active neighbors near a target |
| `peers` | `cards:[Card]` | Supply at most 11 independently verifiable contacts |
| `ping` | `nonce:u64` | Request a clock and liveness sample |
| `pong` | `nonce:u64, clock:ms` | Echo the nonce with the responder's current wall clock |

A `find` is a one-hop request. Filter to eligible, active contacts excluding the requester and the local device. Filter for overlapping scope **before** sorting. Order by ascending `public_key XOR target` interpreted as 32 unsigned big-endian bytes. Return the first 11. No reply is required for an empty set. `peers` may also be sent unsolicited to report a new device or a signed address change.

Before storing a card, verify both signatures, device permissions, server, policy, route safety, scope intersection with both sender and recipient, banned keys and short-ID uniqueness. Ignore an older or equal advertisement counter, and reject a changed scope for the same device key. Never forward the raw discovery request or probe arbitrary URLs. A stored address is a hint. The next connection MUST prove the advertised key again.

Reference bounds are 96 retained remote contacts and at most 11 active remote links per device. These are local admission limits. A partitioned group has no global counter. The client bounds simultaneous outbound attempts to eight minus pending handshakes. Prioritize new and overdue routes, apply exponential retry delays from 1 to 64 seconds with less than 500 ms of random jitter, and avoid repeated dials to an already connected key. A newer contact bypasses the backoff. Multiple stale endpoints must not starve new ones.

### Optional check before leaving a voice channel

A client MAY use existing discovery messages to display a short-lived hint about connectivity **between the other members**. The reference client snapshots the authenticated links to the other participants present in its current voice channel. If there are at least two, it sends a normal `find` with its own key to each one. It limits checks to one per three seconds. No profiling or diagnostic object is sent.

Count each unordered pair at most once. For a pair A and B, A must report B's current verified card on A's link and B must independently report A's current verified card on B's link. Ignore cards outside the snapshot and never treat advertisements as grants. Discard the result after 15 seconds, on changes to this channel's participants or links, or when a target's card changes. Never persist or export the individual results.

This is advisory. Draft 2 does not bind `peers` to a request nonce. Unsolicited or delayed advertisements can contribute to the display. Reports can be misleading, absent or outdated. They cannot prove another pair's current transport path, successful media delivery or future availability. Membership and media decisions MUST NOT depend on the check.

## Continuity and failure detection

Send a random ping approximately once per second. Replace an unanswered ping after four seconds. Accept only a reply matching an outstanding nonce on the same connection. Estimate round-trip time using a monotonic clock. An approximate remote clock offset is `clock + RTT/2 − local_receive_wall_time`. Reject nonsensical measurements. Do not use this estimate for authorization.

A closed link is removed immediately. The reference client checks for inactivity at one-second intervals and disconnects peers silent for more than 11 seconds. Refresh neighbor discovery approximately every 30 seconds, including after a network change. Redistribute changed address cards on every eligible live link. A peer maintaining the same device key can resume calls after re-authentication and presence exchange.

The temporary coordinator is the minimum short ID among present participants in the local voice room, including self. When outside voice consider all present members. Clients recompute independently after a presence or topology change. The coordinator performs periodic inventory exchange with neighbors. It does **not** acquire the owner's key, grant new membership, relay all voice or determine channel permissions. Different views are possible during a partition. On rejoin, compare signed revisions, reconcile history and deterministically resolve competing broadcasts.

## Recovery without a reachable contact

A member can share a current card out of band as `"P2PR2-" || b64(UTF8(JSON(Card)))`, limited to 2,048 bytes. A receiver must already possess its own permit for this server. Verify the card as a regular contact, reject self, disjoint scope, revoked access, an older counter or a different card at the same counter. Reusing the identical current card is allowed to request an immediate dial. Connect with `hello`.

A recovery code discloses device and route metadata. Send it only in private. It has no `token` and cannot enroll a new identity. A leaked card cannot impersonate its subject without possession of the corresponding device key.

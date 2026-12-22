# Chat replication

Both text and voice channels have a text history. Authorized members can receive the channel's retained history when joining, including material predating their admission. The owner should create a separate channel or clear its history before granting access if this is undesirable.

## Operations

```text
{"t":"have","room":id,"generation":u64,"fingerprints":[u64]}
{"t":"history","room":id,"events":[Event],"fresh":boolean}
{"t":"typing","room":id}
{"t":"direct","note":Whisper}
```

After authorization send `have` for every shared channel, even for an empty local feed. Limit the array to 456 fingerprints. Only respond if both grants allow the channel and the current generation matches. Send missing events in pages of at most three, with `fresh=false`. An empty diff requires no reply. Pace the queue, replacing obsolete inventories and rechecking authorization and generation before every page. The reference implementation sends at most one catch-up page per link per 100 ms.

Locally generated events use `fresh=true` and go directly to currently connected members with access to that channel. Use the flag only to decide whether to notify the user. Periodic inventory exchange and reconnection repair missed deliveries. There is no guarantee of permanent archival or immediate global convergence across partitions.

## Signed records

```text
Event { proof:Signed<Permit>, body:Signed<Note> }
Note {
  server:key, room:id, generation:u64, author:key,
  nonce:u64, created:ms, revision:u32, change:Change
}
Change = {"post":{"profile":profile,"text":string}}
       | "erase"
       | {"vote":{"mask":u8}}
```

The owner signs the signer's permit. The signer signs the note with label `history`. The original post's author remains in `author` on **every** revision, including votes from other people and deletions by the owner. The forwarding peer may differ from the signer.

Verify both signatures, the local and forwarding scopes, signer's permit and ban status, server, room, current channel generation, positive nonce and revision. Reject zero timestamps and creation times over ten minutes ahead of local wall time. Ignore invalid or obsolete individual records during synchronization. A stale history entry must not tear down an active call.

- **Post or edit** requires the original author's signature. Choose a random nonzero nonce, current millisecond creation time and revision 1 for a new post. An edit increments the revision while keeping the identifying fields. Text must be trimmed, nonempty, at most 1,500 Unicode scalar values and at most 16 lines. The only permitted control character is LF. Validate the attached public profile.
- **Erase** requires either the original author or the server owner. Use the same identifying fields and advance the revision. Retain a tombstone so a later replay cannot restore the post while that record remains in the feed.
- **Vote** may be signed by any authorized member. A signer's absolute six-bit mask uses bits 0 through 5 for reaction indices 0 through 5. In index order the reference icons mean heart, thumbs up, smile, fire, star and lightning. Zero clears that signer's reactions. Revisions start at 1 and advance per target and voter. Reapplying a vote is idempotent. Votes may arrive before their target.

## Deterministic merge

```text
identity = raw_author_key || BE64(generation) || BE64(nonce) || BE64(created)
message_id = max(1, BE64(SHA256(identity)[0:8]))
fingerprint = BE64(SHA256(ASCII(event.body.sig))[0:8])
rank = (change is erase, revision, fingerprint)
```

The fingerprint hashes the **encoded, unpadded signature string**. These 64-bit values support ordering and reconciliation only. They are never authentication evidence. Verify every incoming document even when a fingerprint was previously advertised.

Store at most 200 posts or tombstones keyed by `(created, message_id)` and 256 votes keyed by `(created, message_id, raw_signer_key)`. Keep the lexicographically greatest rank per key, with true greater than false. For each collection, evict its smallest key on overflow. Display visible posts in increasing key order. Ignore votes without a visible target. Purge records authored or signed by a banned device. A new channel generation invalidates the previous feed, including its tombstones.

Retention and erasure apply to cooperating clients. A participant can keep an independent copy of content it already received. A disconnected participant can also miss updates beyond a bounded retention window.

## Direct text and typing

Send `typing` only to peers that can see the channel. It has no persistence or forwarding semantics.

A `direct` object is sent over the authenticated one-to-one connection to the intended recipient. Its `note` is exactly one of the following values.

```text
{"say":{"id":u64,"text":string}}
{"edit":{"id":u64,"text":string}}
{"react":{"id":u64,"icon":u8}}
{"remove":{"id":u64}}
"typing"
```

Choose a nonzero random ID unique within the active two-party thread. Apply the channel text limits. Only the sender of a message may edit or remove it. Reaction indices 0–5 toggle the reacting member's entry on this ordered link. After negotiating the optional feedback feature, indices 6–95 work on the same ordered link and have the same per-user limit as channel feedback. Keep at most 200 recent messages in the live protocol state. Never include direct text, typing indicators or reactions from this thread in the public feed, a relay plan, a peer snapshot or a diagnostic export. There is no offline direct-message queue.
In Manga 2.2, a separate local archive retains the most recent 1,000 messages per server and pair of full device identities. It uses the local account's protected storage. The archive is outside the network state. These rows do not qualify for editing, reacting or requesting a file once their live counterpart is gone. Clearing a local copy sends no removal to the other participant. Removing one's own live message sends `remove` and cooperating clients update their copies. A reply to an archived message only includes a reference, so the recipient needs their own copy to resolve it.

## Optional private groups

An authenticated ping with the eight ASCII bytes `dTgrp001` interpreted as a big-endian u64 offers private groups. For live-only delivery, require the offer from every other member on their current connection. A pong by itself does not negotiate support. This feature includes the full 96-reaction set for group messages.

```text
{"t":"group","members":[Key],"note":Whisper}
```

- Send the same object separately over the authenticated links to exactly the selected peers. Include the sending and receiving devices in `members`. List 3 through 10 distinct full keys in strictly increasing raw byte order. Reject a display ID collision. Any membership change starts a separate conversation without copying its history.
- Validate the sender against its connection. All listed peers must have live presence, current grants for the same server, pairwise overlapping scopes and no active local block. Each receiver independently checks its own links. Never route through the owner or another member. The reference sender reserves room on all outgoing queues before committing a local post. Acceptance cannot guarantee delivery across a disconnection.
- Apply the same `Whisper` format, length, authorship, live retention and local erasure rules as direct text, with one separate thread per member set. Keep at most 24 live groups. Discard the live thread when a member disconnects. Never broadcast, replay or include these records in shared snapshots. Each member can independently retain the latest 1,000 messages in protected local storage.
- For local lookup and attachment requests, compute `SHA256(ASCII("Manga/private/group/1/") || raw_server_key || concatenated_sorted_raw_member_keys)`. This identifier carries no permissions. Keep the full ordered list for validation.

## Optional group delivery

Offer `dTgrp001` then a `ping` whose big-endian nonce spells `dTgrp002`. Send `group_sync` only to authenticated members that offered both. A pong alone is insufficient. Live-only peers can still use the previous operation when everyone is present. An offline member needs this extension to receive queued changes. Typing stays ephemeral. A legacy edit, removal or reaction cannot modify a queued record.

```text
{"t":"group_sync","members":[Key],"frame":GroupFrame}
GroupFrame = {"kind":"deliver","message":Envelope,"receipts":[Receipt]}
           | {"kind":"confirm","token":Digest,"receipts":[Receipt]}
Envelope = {"data":b64,"tags":[Tag|null]}
Receipt = {"by":Key,"tags":[Tag]}
Tag = b64(16 bytes)
GroupLetter = {"server":Key,"group":Digest,"by":Key,"id":u64,"time":u64,"version":u64,"body":Body}
Body = {"kind":"message","profile":Profile,"text":Text}
     | {"kind":"remove"}
     | {"kind":"reactions","owner":Key,"icons":[u8]}
```

Apply the same fixed, sorted membership and group identifier as above. Bind the local device, the authenticated peer and every issuer to this group on this server. Require current permits with pairwise overlapping scopes and check blocks before receipt and transmission. A previously authenticated contact may supply an offline device’s cached permit. A roster listing alone cannot. An owner outside the group never receives the operation.

### Authentication by each recipient

The provisional `dTgrp002` format authenticates the letter and each receipt separately for every recipient. `data` encodes the exact UTF-8 JSON bytes of the letter, at most 12,288 bytes before base64url encoding. Use those decoded bytes directly. Never reserialize before computing the token or checking a tag.

Use the server-specific Ed25519 device keys. Convert the peer public point to its Montgomery u-coordinate through the library. For interoperability, the local scalar input is the first 32 bytes of SHA-512 of the 32-byte Ed25519 seed. [X25519](https://www.rfc-editor.org/rfc/rfc7748.html#section-5) clamps it. Reject an all-zero shared secret. See also [Ed25519 key generation](https://www.rfc-editor.org/rfc/rfc8032.html#section-5.1.5) and [HKDF](https://www.rfc-editor.org/rfc/rfc5869.html). In the following expressions use raw bytes for keys and digests, one byte for zero, ASCII for literals and unsigned lexicographic ordering on the two Ed25519 public keys.

```text
shared = X25519(local_scalar_input, peer_montgomery_u)
info = server || group_id || min(from, to) || max(from, to)
pair = HKDF-SHA256(ikm=shared, salt="dTalk/private-group/pair/1", info=info, length=32)
token = SHA256("private-group-token" || 0x00 || letter_bytes)
tag(kind, payload) = HMAC-SHA256(pair, kind || 0x00 || from || to || payload)[0:16]
message_tag = tag("message", letter_bytes)
receipt_tag = tag("receipt", token)
```

Every tag array follows the sorted membership with the **issuer** omitted. For a message the issuer is `GroupLetter.by`. For a receipt the issuer is `Receipt.by` and its recipients include the original author. Each array has exactly one slot per other member. Verify the local slot with a constant-time MAC check. Clear temporary key material after use. Never serialize derived keys. The [Python implementation](../../examples/python/README.md) in `examples/python/vectors.py` produces the `group_delivery` values and wire examples in the [test vectors](../../mesh/tests/vectors.json).

### Receiving and forwarding

1. Validate all lengths, fields, membership and message contents. For an unknown token, reject a letter attributed to the local device. Require a present, valid tag for this device from the author. A missing or invalid slot discards that frame. Leave the link open for another copy. A previously stored token only needs receipt processing, even if the sender included a letter. A stand-alone confirmation needs a locally known token.
2. The author implicitly holds the record. Require a distinct issuer other than the author for each receipt. Verify this device’s slot in every foreign receipt against the same token. Accept a receipt in the local device’s name only as an exact echo of its stored receipt. A forwarding member must supply its own receipt. Reject the entire change on any failure.
3. On first acceptance, issue the local receipt for all other members. For each accepted receipt, including the local one, set the corresponding **message** slot to `null`. Keep all receipt tags intact to allow devices with incomplete counts to catch up. Preserve the other message slots. A fully delivered letter has only null slots.
4. Save the new state atomically before acknowledging or forwarding. On failure keep the previous state. Every `GroupStore` must authenticate reads bound to server, device and group. Loading verifies the structure and fields of this protected snapshot because some message tags are already gone. Never place records in channel history, directory entries, recovery codes or diagnostics.
5. Send a letter to a member missing the record and exchange confirmations with holders. Reconcile outstanding versions on reconnect. Repeated deliveries produce no new timeline row or alert. An acknowledgement concerns a device copy only. It conveys no read state or file availability.

The original ID and Unix time in milliseconds are nonzero. Start at version 1. Only the original author can replace the message with a strictly higher version and the same creation time and profile. An edit may arrive before the original. A removal requires version 2 or higher and prevents older posts from reappearing. Private package cards cannot be edited as chat text.

For reactions, `owner` identifies the author of the referenced post. Keep a separate version sequence per reactor and post. Replace that member’s icons with the entire strictly increasing list, including an empty list to clear. Use indices 0–95, at most eight outside the first six. Require the original post and check its owner and creation time. Retry early reactions after the post arrives.

The desktop client retains at most 1,000 message roots per group and 24 local groups. Retire fully confirmed entries first. Reject new sends if all slots are pending. Bound catch-up per link. Clearing one local row stops its delivery on that device and retains a bounded list of discarded IDs. Clearing the conversation removes the local queue. Other devices keep their copies. Sending `remove` is a separate author-only operation.

### Limits and pending review

Either endpoint can generate its pair’s tag. A third party cannot use it alone to establish which endpoint produced it. A forwarder cannot verify tags for other recipients. An author can withhold usable tags or send inconsistent versions. Each device enforces the version rule locally. The scheme provides no global proof of consistency or forward secrecy for authentication keys. The private package headers [`hub-package` and `hub-file`](hub.md) still carry device signatures and require separate review.

**Independent security review is pending before release.** This design also uses the long-term device signing key for key agreement. [ed25519-dalek advises against this reuse in general](https://docs.rs/ed25519-dalek/latest/ed25519_dalek/struct.SigningKey.html#method.to_scalar_bytes). Passing interoperability tests does not resolve that decision.

## Text conventions

These conventions use ordinary signed posts and pairwise text. All metadata counts toward the usual limits. Older clients can display the plain text. No markup grants access, loads a remote resource or starts a transfer.

- A reply starts with `↪ manga://reply/` followed by the original message ID as 16 hexadecimal digits, LF and the body. Use `quiet` in place of `reply` to omit the reply mention. A reply preview resolves against the current conversation. A copied `manga://message/<id>` link has the same scope.
- Use `thread` in the same position for a contribution to a topic rooted at that message. For an inline reply inside that topic use `↪ manga://thread/<root>/reply/<target>` or `↪ manga://thread/<root>/quiet/<target>`, followed by LF and the body. Both identifiers are 16 hexadecimal digits. A topic does not change channel membership or visibility. The root and contributions share the original retention window. The 2.4 client opens replies in a side thread and also groups older inline replies by their visible root. It leaves missing or cyclic references in the main conversation.
- The exact token `@silent`, followed by a space or newline and nonempty content, is interpreted only at the start of the body after an optional reference. Compatible clients suppress the incoming sound while keeping normal unread counts. Strip this one token for display and mention matching. Use `<@id>` to name a person called `silent` at that position. Carry the directive on each separate attachment in a batch. Older clients may show it as text and play their usual alert.
- A poll begins with `📊 ` and a question of up to 200 characters. Two through ten lines follow. Each line has its position's ballot icon (`❤ 👍 😀 🔥 ⭐ ⚡ 🚀 🎮 🎉 🎵`), one space and a distinct answer of up to 100 characters. The last line is `manga://poll/one/<deadline>` or `manga://poll/multi/<deadline>`. Use Unix milliseconds, zero for no deadline and 1 to end voting early by editing only the deadline. Preserve any preceding reply or topic reference.
- The first six ballot positions use original reactions 0 through 5. The final four require extended reactions 27 through 30. Offer no more than six answers for a direct contact without the feedback extension. Count only reactions for the listed answers. A participant can remove votes while voting remains open. The client implements single selection and deadlines. Older clients may still send reactions independently. Votes are public within the conversation and unsuitable for binding decisions.
- A leading `@everyone` or `@here` token after any reference and silent prefixes can denote a channel-wide mention. Only accept this hint from the authenticated server owner on a fresh channel post. Exclude away recipients from `@here` alerts, honor local suppression, and never treat a group chat, direct message or ordinary member post as a channel-wide mention. No separate wire operation is required.
- A current-conversation link uses `manga://message/<message>`. The channel form `manga://channel/<server>/<room>/<message>` uses the first 16 bytes of the SHA-256 digest of the server public key, a u32 channel and a u64 message, all as fixed-width lowercase hexadecimal. This label is a navigation aid. Resolve only within the selected server and its authorized channels. Never use it to join a server, grant access, switch voice calls or look up private conversations.
- Bookmarks, personal pins, reminders, drafts and mute choices are local. Shared pins use the extension below.

## Optional channel feedback

An authenticated **ping** with the eight ASCII bytes `dTfdb001` interpreted as a big-endian u64 offers shared pins and extended emoji reactions. Wait for the remote offer on each link. A pong alone carries no offer. Unextended links continue using only the base six-bit votes and matching direct reactions.

```text
{"t":"feedback","room":id,"frame":{"kind":"have","generation":u64,"fingerprints":[u64]}}
{"t":"feedback","room":id,"frame":{"kind":"update","events":[Event]}}
Change = {"feedback":{"icons":[u8],"pinned":boolean}}
```

Exchange inventories only for shared channels. Keep the same signed `history` domain, original target identity, grant checks, revision ordering, bans, trust filters and generation checks as for votes. Use an independent collection with at most 256 entries per channel keyed by `(created, message_id, raw_signer_key)`. A page contains one through three events. An empty inventory requests all available records. Recheck scope when serving every page. Store the collection separately from the base history in snapshots. Reject a feedback record in a base history batch and vice versa.

Each record carries the absolute additional reactions of its signer, in strictly increasing order, up to eight distinct indices from 6 through 95. The fixed ordering is defined by the [emoji table](../../protocol/src/emoji.rs). The first six entries retain the base meanings. The owner may also set `pinned` for the target. Reject `true` from any other signer, including the post author. Changing the pin preserves the owner's icons and vice versa. Retain a cleared record to supersede earlier revisions. Merge visible feedback only with an existing post. A personal pin stays independent. Feedback carries no message text and creates no unread notification.

## Optional file transfer

The following rules describe inline attachments. Manga 2.4 uses [private packages](hub.md#private-conversations) for files and folders selected in a direct or group conversation. The inline byte limit does not apply to that profile. The chat contains a short reference and the ordinary hub worker handles the file data.

An authenticated ping with `dTatt001`, encoded as for feedback, offers on-demand file transfer. Wait for the peer's ping on this connection before sending any `attachment` frames or a direct attachment. A channel may contain an ordinary descriptor even when a reader has an older client.

```text
<optional caption followed by LF>
📎 <name>
manga://file/<token>/<size>/<digest>
```

The descriptor must end the original message. Encode the nonzero random token as 16 lowercase hex digits, the byte length as canonical decimal from 1 to 10,485,760 and the SHA-256 digest as 43 unpadded base64url characters. Wrapping the filename in `||` marks a spoiler. Validate the canonical representation. Limit the filename to 120 UTF-8 bytes and the [portable name policy](../../mesh/src/attachment.rs). No path components, device names or control characters are allowed. Treat metadata as untrusted even after transport authentication.

```text
{"t":"attachment","frame":{"kind":"get","room":id_or_zero,"message":u64,"request":u64}}
{"t":"attachment","frame":{"kind":"get","group":"base64url","room":0,"message":u64,"request":u64}}
{"t":"attachment","frame":{"kind":"data","request":u64,"offset":u32,"data":"base64url"}}
{"t":"attachment","frame":{"kind":"cancel","request":u64}}
{"t":"attachment","frame":{"kind":"missing","request":u64}}
```

- Send `get` to the original author over an authenticated link only after the reader requests the file. Pick a fresh nonzero request ID. Room zero with no `group` field selects the current pairwise thread. A group download requires room zero and the unpadded base64url group identifier. Reject explicit null. Recheck the author’s live connection, the fixed membership, the message and all grants before each block. The token and digest cannot authorize a download.
- Authorize both grants and the original, still visible message on every block. For a channel verify its current generation and both scopes. For direct text verify the author and the exact device on this link. Never mirror an attachment through another member. If the file is unavailable answer `missing`. A new request replaces any previous upload on that link.
- Only accept data from the requested author with the current request ID. Count offsets in decoded bytes starting at zero, using contiguous blocks of 4–48 KiB except for a shorter final block. Limit encoded data to 65,536 characters. Reject empty, oversized, malformed or out-of-order blocks. Discard partial data on cancel, access change, descriptor change, timeout or disconnect. Verify total size and digest before decoding, presenting or saving anything.
- Manga keeps one download active, times out after 20 seconds without progress and sends at most one 16 KiB block per maintenance tick during a call. Otherwise it serves at most two peers per tick with up to 48 KiB each. It skips busy links. Publications live in session memory with a combined 64 MiB and 128-file limit. Private publications expire with the link. A descriptor can outlive its bytes.
- Saving is explicit. The desktop chooses a new file in the selected folder, appends `.download` to unfamiliar extensions and never executes the result. A saved copy remains the recipient's responsibility.
- A participant may also keep a private attachment in local protected storage with an explicit click. Bind it to the exact server, local device, conversation, message ID and descriptor. Reopening a local copy does not republish it. Drop it when its message is removed, evicted or loses that descriptor. Manga limits these copies to 128 files and 128 MiB per device and server.

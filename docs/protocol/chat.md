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

## Ephemeral text

Send `typing` only to peers that can see the channel. It has no persistence or forwarding semantics.

A `direct` object is sent over the authenticated one-to-one connection to the intended recipient. Its `note` is exactly one of the following values.

```text
{"say":{"id":u64,"text":string}}
{"edit":{"id":u64,"text":string}}
{"react":{"id":u64,"icon":u8}}
{"remove":{"id":u64}}
"typing"
```

Choose a nonzero random ID unique within the active two-party thread. Apply the channel text limits. Only the sender of a message may edit or remove it. Reaction indices 0–5 toggle the reacting member's entry on this ordered link. Keep at most 200 recent messages in memory. Never include direct text, typing indicators or reactions from this thread in the public feed, a relay plan, a peer snapshot or a diagnostic export. There is no offline direct-message queue.

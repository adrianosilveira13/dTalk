# Admission and access control

This chapter uses `Name { field:type }` to describe a JSON object. `Signed<T>` is the two-string envelope from [Encodings and trust](encoding.md). Its `data` decodes to the exact JSON bytes of `T`. `[T]` means an array. Identifiers are scoped to one server, even when two profiles or channel IDs look identical.

## Creating a server

Generate a fresh Ed25519 owner key and use its public key as `server`. Create a nonempty directory, publish revision 1 and issue an unrestricted permit for the same public key. Persist the private key, permit, catalog and local policy in a protected store before advertising the address. Do not derive the authority from a channel name or from whichever participant has the lowest latency.

The reference owner maintains a grant ledger, its unexpired invitation hashes, a contact list and a signed ban list. The short-lived enrollment credential and the durable device credential have different lifecycles.

## Invitations

```text
Offer {
  server:key, name:name, policy:"isolated"|"hybrid"|"community",
  route:Route, token:b64, expires:ms, single:boolean, scope:id
}
invitation = "P2P2-" || b64(UTF8(JSON(Signed<Offer>)))
```

The invitation has a maximum length of 2,048 bytes including the prefix. The name is a display hint. The owner signs the offer with label `invite`. The token is 32 random bytes. Only the SHA-256 of those raw bytes needs to be stored on the owner. Store its scope, expiration, single-use flag, redemption count and the first redeeming key for a spent single-use token. The reference owner caps its live ledger at 40 invitations. Revocation removes a token from this ledger.

Scope zero gives access to every current and future channel of this server. Other values grant one specific channel. The owner can select any existing channel. An expiration of zero means no expiration. Otherwise the current time must be strictly less than `expires` on both ends at redemption. A time limit on an invitation does not expire a granted membership.

Treat an invitation as a bearer secret. Never submit it to an address lookup service or to other members. Use a masked paste field, an authenticated private delivery channel and a human check of the signing key. An attacker who substitutes an entire invitation can offer a different, validly signed server.

## Device permits and contact cards

```text
Permit { server:key, device:key, scope:id }
Advert { server:key, device:key, counter:u64, route:Route }
Card   { proof:Signed<Permit>, route:Signed<Advert> }
```

The owner signs the `permit`. The permitted device signs the `route`. Advertisements use a strictly increasing positive counter persisted across restarts, incremented before each new announcement or changed endpoint. A contact card includes no bearer token. The server key must match the local authority in both documents. The advertised device must equal the permitted device. A direct presentation must also match the authenticated transport identity.

Each permit MUST pass all of the following checks before use.

- Verify the owner signature and bind the exact server, device and scope. The owner's own permit has scope zero.
- Reject a banned device or a nonzero scope missing from the latest trusted charter.
- Require intersection of local and remote scopes for a link. Either scope may be zero, or the two nonzero IDs must match.
- For each specific operation require both grants to allow the nonzero room and require the applicable channel descriptor. A full device cannot bridge traffic between two restricted peers.
- For LAN cards received directly, compare the signed IP with the authenticated socket's observed remote IPv4 address. The source port of an outbound connection may differ from the signed listener port.

A stored permit is public evidence. Its presentation alone is insufficient to establish possession of the device key. Never accept forwarded cards as live authentication.

## Catalog and revision rules

```text
Channel {
  id:id, name:name, icon:u8, kind:"voice"|"text", generation:u64
}
ChannelRef { id:id, hash:b64 }
Charter {
  server:key, revision:u64, name:name, icon:u8,
  policy:"isolated"|"hybrid"|"community",
  channels:[ChannelRef], banned:[key]
}
Catalog { seal:Signed<Charter>, entries:[string] }
```

The owner serializes each Channel as a UTF-8 JSON object of at most 512 bytes and computes its SHA-256 digest. `hash` is the base64url digest. The owner signs the ordered index with label `charter`. Each `entries` element is a JSON **string containing the original channel JSON**. Hash its UTF-8 bytes after decoding the enclosing string. Do not hash the quoted outer form or reserialize the descriptor.

The signed index has 1–24 unique, nonzero IDs. Each generation is a positive random `u64`. A rename keeps its generation. Clearing history replaces the generation. Channel deletion removes its reference. Never reuse a deleted channel ID. At most 256 banned keys are allowed. The owner key cannot be banned. Reject duplicate bans and any revision that drops a previously verified ban. The policy is immutable for this server.

The recipient sees the index including opaque IDs, hashes and banned keys. Send only permitted descriptor strings, up to 24. The random generation inside a hidden descriptor makes its name harder to guess from a digest. A narrowed permit can still learn metadata such as the number of channels. It receives no hidden descriptors, history or media.

Accept a higher owner-signed revision. For an identical revision require the **identical signed seal** and allow previously missing entries to be filled in. Reject a lower revision or conflicting seal. Validate each supplied entry against its reference and the recipient's scope, rejecting duplicates. Reuse a cached entry only if its digest still matches. Hide channels with missing or changed descriptors until a matching one arrives. This permits a scoped member to relay a newer signed index to a full member.

Before publishing a new revision, the owner must durably commit its signed seal, channel changes, contact removals, history invalidations and affected invitation ledger as one update. A failed local commit must leave the existing directory active and must never produce a remote announcement. Report failure to the operator. Separate peers may keep the first valid seal they see at a revision indefinitely. Never broadcast two seals for the same revision.

On update, invalidate old channel generations, remove disallowed contacts and media routes, purge revoked authors and signers, recheck pending history deliveries and close affected links. When revoking a connected device send only the new seal with empty `entries` before disconnecting. Distribute the update to remaining peers. The owner also invalidates open invitations on a device ban, since a removed participant could know a reusable token.

## Enrollment exchange

1. Decode the offer, verify its signature, scope, route, policy and expiration, obtain consent and generate a fresh per-server key.
2. Connect to the signed endpoint and authenticate the owner key. The initiator sends `{"t":"enroll","token":b64}` as its first control object. The owner derives the prospective member key from the link.
3. The owner checks its current ledger, authorization limits, key collisions, membership and capacity. It generates a signed permit and commits the redemption **before** replying. Failure yields `{"t":"refuse"}` or a closed link.
4. Success yields `{"t":"grant","owner":Card,"proof":Signed<Permit>,"catalog":Catalog}`. Here `owner` is the owner's contact card. `proof` is for the joining device. The catalog is filtered for this new permit.
5. Verify the owner card, proof, server key, exact guest key, scope, policy, charter and descriptors. Require at least one accessible descriptor. Persist the new identity before sending `hello` on this same connection.

If the link ends after redemption and before delivery, retry with the **same device key** while the invitation is valid. A single-use token may be retried only by its bound device and must count as one use. The reference client makes one bounded retry. Never retry an explicit refusal as a different identity. A confirmed member uses `hello` on future links and no longer needs a bearer token.

A permanent permit is valid until the signed directory withdraws it. Revoking an unused invitation prevents future redemption. Removing a contact locally does not revoke someone else's permission. Losing the sole owner key prevents new admissions and administrative updates.

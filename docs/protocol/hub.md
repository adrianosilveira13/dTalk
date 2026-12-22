# Optional server file hub

A hub belongs to one server. Members advertise ordinary files and exchange verified pieces on their existing authenticated links. The application has no central file store or public tracker. The [chat attachment profile](chat.md#optional-file-transfer) retains its own size and retention rules.

## Negotiation and visibility

Offer this profile with a `ping` whose nonce is `7229518155204276273`, the unsigned big-endian value of ASCII `dThub001`. Require both offers on each link after admission. A pong does not establish support. Older clients can continue their regular session. Wrap every frame below as `{"t":"hub","frame":…}` in an ordinary control record. See [HubFrame](schema.json) for the closed field sets.

Check the current charter, server, live connection, local trust decisions and permit of the other endpoint on each transfer. Both endpoints and the original author must have valid grants with pairwise overlapping scope. A server-wide member can exchange a scoped author's listing with another member in that scope. Caching by that member does not expand the author's audience. Drop stale requests on reconnect. Stop offering data immediately on withdrawal, loss of permission, local pause or a changed file.

## Signed catalog

An `announce` frame has a `permit` signed by the owner and an `update` signed by the original publishing device under [label `hub-file`](encoding.md). Verify both original envelopes, including when another authorized member forwards them. The decoded update is a HubListing.

| Field | Meaning |
| --- | --- |
| `server` | Server public key from the current authenticated session and the permit |
| `id` | Object containing the permit's device key as `author`, `slot` in 0–255 and a positive `u64` `revision` |
| `file` | Null for a withdrawal, otherwise a HubFile |

A HubFile has `name` (one file name), `size` (bytes as a lossless `u64`), `by` (the author's profile name), `when` (positive publication time in ms) and `root` (the 32-byte tree root in unpadded base64url). Display names and times are author claims. Only the signing key identifies the publisher.

Manga accepts at most 255 UTF-8 bytes in a file name. It rejects blank or hidden names, outer whitespace, trailing dots, controls, directional overrides, reserved device names, separators and Windows-reserved punctuation. Never interpret a remote string as a path. Select the directory locally and handle collisions without overwriting an existing entry.

Keep the highest valid revision for each author and slot. An equal revision must carry the identical signed update. Reply to an older revision with the more recent signed envelope. A newer revision replaces the previous publication and cancels any unfinished work for its old ID. Retain withdrawals to suppress stale listings, including when the author is offline. A slot can be reused with a higher revision. New IDs inherit no paths, parts or sharing decisions. Completed user files survive all catalog changes.

## Pieces and availability

A piece is 524,288 bytes except for the final piece. Let `N = max(1, ceil(size / 524288))`. The empty file has a single zero-length piece. Indices start at zero. All offsets into the file use checked wide arithmetic. There is no chat-style payload ceiling. The destination filesystem, device space and representation of `size` still apply.

A `have` frame carries `id` and `parts`, describing this connection only. Null retracts availability. An object gives counts of verified contiguous pieces at the beginning (`front`) and end (`back`) plus a boolean `seed`.

- A seed explicitly shares the complete verified file with `front = N`, `back = 0` and `seed = true`.
- A downloading peer has `seed = false` and `front + back < N`. Two zero counts indicate a peer waiting for its first piece.
- The union of available pieces is complete when the maximum front count plus the maximum back count covers N. Two peers may therefore cover the file even with no seed. The counts describe availability claims, never integrity.

Offer a signed listing before reporting its parts. Update availability during transfer and when pausing, finishing or stopping. Do not persist live counts. A peer can serve the verified pieces it has during an active download. Manga stops sharing after verification by default. Seeding the completed copy requires an explicit choice. The original publisher consents by publishing.

## Transfer

| Frame | Required behavior |
| --- | --- |
| `get` | Send the exact `id`, a nonzero `u64` `request` unique among pending requests in this direction, and a zero-based `piece` less than N. |
| `data` | Echo `request`. Send `offset` within the piece, `proof` and `data`. The latter is unpadded base64url of the next 65,536 bytes or the exact remaining bytes, whichever is smaller. |
| `cancel` | The requester abandons this `request`. Stop sending it. |
| `reject` | The provider cannot serve this `request`. Try another source or wait. |

Offsets start at zero and increase by the exact decoded block length. At offset zero send a base64url proof, including an empty string for a one-piece file. Later blocks carry a null proof. An empty file sends one block with an empty string in both fields. Ignore late replies and never combine bytes across different requests, connections or IDs. Manga bounds concurrent work, requests opposite ends of the gap and retries stalled pieces after 12 seconds. It paces bulk frames separately from chat and voice. A source may disappear between two blocks.

## Verification

Use SHA-256 and 32-byte nodes. The leaf of piece P is `SHA256(0x00 || P)`. An internal node is `SHA256(0x01 || left || right)`. Combine adjacent siblings from left to right, promoting a final unpaired node unchanged. The single remaining node is the signed root.

For piece i at a level of width n, consume the next sibling only when `(i XOR 1) < n`. Combine it on the left if i is odd and on the right otherwise. Then set `i = floor(i / 2)` and `n = ceil(n / 2)`. Stop at width one. The proof is the concatenation of these siblings in ascending level order. It contains at most 45 hashes (1,440 bytes). Require exact proof consumption, the expected piece length and the signed root before advancing either frontier. Check the bytes before forwarding them.

Manga builds levels on disk, keeps bounded piece buffers and verifies the whole file before a non-overwriting final rename. A protected local checkpoint records the publication, transfer state and file identities for resumption. Pausing keeps verified parts. Cancelling removes the owned temporary file. Never open received content automatically. Integrity checks cannot establish that the content is safe to open.

## Interoperability checks

The [Python fixture](../../examples/python/README.md) downloads a two-piece file in reverse order and returns a different two-block file. Rust checks that its completed copy survives withdrawal. Run the [conformance commands](conformance.md) or just the hub fixture.

```sh
cargo build --locked -p peer-rooms --example hub
python examples/python/hub.py
cargo test --locked -p peer-rooms --test hub
```

To interrupt an active download on a private loopback relay and confirm that the same transfer resumes after restart, run the relay integration test. It checks the route on both devices throughout the outage.

```sh
cargo test --locked --manifest-path mesh/relay/Cargo.toml --test route_privacy hub::
```

The optional large-file test writes more than 8 GiB of temporary data. Set the temporary directory to a volume with enough space.

```sh
cargo test --locked --release -p peer-rooms --test hub transfer_beyond_four_gibibytes -- --ignored
```

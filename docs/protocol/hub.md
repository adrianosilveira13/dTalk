# Optional server file hub

A hub belongs to one server. Members advertise ordinary files and exchange verified pieces on their existing authenticated links. The application has no central file store or public tracker. The optional package extension also serves private conversations. The separate [inline attachment profile](chat.md#optional-file-transfer) retains its own size and retention rules.

## Negotiation and visibility

Offer this profile with a `ping` whose nonce is `7229518155204276273`, the unsigned big-endian value of ASCII `dThub001`. Require both offers on each link after admission. A pong does not establish support. Older clients can continue their regular session. Wrap every frame below as `{"t":"hub","frame":…}` in an ordinary control record. See [HubFrame](schema.json) for the closed field sets.

Check the current charter, server, live connection, local trust decisions and permit of the other endpoint on each transfer. Both endpoints and the original author must have valid grants with pairwise overlapping scope. A server-wide member can exchange a scoped author's listing with another member in that scope. Caching by that member does not expand the author's audience. Drop stale requests on reconnect. Stop offering data immediately on withdrawal, loss of permission, local pause or a changed file.

For packages, also exchange `dThub002` pings (nonce `7229518155204276274`). A peer must implement both profiles before exchanging package headers, indexes, coverage, numbered requests or private withdrawals. A `dThub001`-only peer can still send, receive and seed ordinary single files. Keep capability state per connection and renegotiate it on reconnect.

## Signed catalog

An `announce` frame has a `permit` signed by the owner and an `update` signed by the original publishing device under [label `hub-file`](encoding.md). Verify both original envelopes, including when another authorized member forwards them. The decoded update is a HubListing.

| Field | Meaning |
| --- | --- |
| `server` | Server public key from the current authenticated session and the permit |
| `id` | Object containing the permit's device key as `author`, `slot` in 0–255 and a positive `u64` `revision` |
| `file` | Null for a withdrawal, otherwise a HubFile |

A HubFile has `name` (one file name), `size` (bytes as a lossless `u64`), `by` (the author's profile name), `when` (positive publication time in ms) and `root` (the 32-byte tree root in unpadded base64url). Display names and times are author claims. Only the signing key identifies the publisher.

Manga accepts at most 255 UTF-8 bytes in a file name. It rejects blank or hidden names, outer whitespace, trailing dots, controls, directional overrides, reserved device names, separators and Windows-reserved punctuation. Never interpret a remote string as a path. Select the directory locally and handle collisions without overwriting an existing entry.

Keep the highest valid revision for each author and slot. For a single file, an equal revision must carry the identical signed update. See the separate metadata edit counter below for packages. Reply to an older revision with the more recent signed envelope. A newer revision replaces the previous publication and cancels any unfinished work for its old ID. Retain withdrawals to suppress stale listings, including when the author is offline. A slot can be reused with a higher revision. New IDs inherit no paths, parts or sharing decisions. Completed user files survive all catalog changes.

## Packages

Send `package` with an owner-signed `permit` and an `update` signed by the publishing device under `hub-package`. Limit the decoded signed body to 4,096 bytes. A public package takes one slot in the same namespace as a single file. Reserve the whole slot, including all its members, for the same publication. A parent ID omits `file`. Explicit zero is invalid.

| Header field | Validation |
| --- | --- |
| `server`, `id`, `by`, `when` | Same authority and time rules as an ordinary file. Private IDs follow the rules below. |
| `edit` | Positive `u64`. Accept a higher edit of the same ID only when every field except `details` and `edit` is unchanged. Reject conflicting equal edits. |
| `details` | Required `title` (1–80 characters), `description` (0–300), `tags` (0–60, comma-separated) and `category` (`games`, `video`, `audio`, `documents`, `other`). Use trimmed strings. Reject controls and directional overrides. Only the description allows internal line feeds. |
| `count`, `length` | 1–4,096 members and 1–1,048,576 bytes of UTF-8 JSON index. The sum of member sizes must fit a `u64`. |
| `digest` | SHA-256 of the original index bytes, encoded in unpadded base64url. Preserve the exact bytes for further distribution. |
| `retired` | Optional original `hub-file` withdrawal for this public slot at a lower revision. A legacy peer can receive this withdrawal when the slot is reused. |
| `audience` | Present only on a private package. See below. |

The index is an ordered JSON array of objects containing only `path`, `size` and `root`. Use the size and piece-root rules for single files. The first object has member number 1. This order is independent of any local display order. Use `/` to join at most 32 safe components and at most 1,024 UTF-8 bytes in total. Reject empty, relative navigation or absolute components, shortcuts (`.lnk`, `.url`, `.desktop`), duplicate paths, file/directory conflicts and aliases. Manga compares each component after Unicode uppercase, lowercase and NFC normalization. Validate the whole index before exposing any member. Resolve paths under the chosen local directory without following links.

Send `index` pages in order with the parent `id`, zero-based `page` and unpadded base64url `data`. Each decoded page is 49,152 bytes except the exact final remainder. Validate the final length, digest and count before committing. A receiver may discard an incomplete assembly. Manga keeps one assembly per link, caps assembly buffers at 8 MiB in total and bounds the catalog to 32,768 package members and 16 MiB of package index and header data per server.

A `coverage` frame carries an `id` with `file` set to the first 1-based member and 1–128 consecutive `parts` entries. Each entry is null or a parts object as defined below. Never run beyond the signed count. Use a numbered `id` in `get` and associate all subsequent blocks with that exact request and member. Single files keep `have` and omit `file`. Do not request unselected content. Each file verifies and completes independently.

A package seed is one device seeding every file. A device offering only a subset is a peer. A file may still be available through complementary peers. The package is available when each file has complete coverage, even if there are no package seeds. Favorites, priorities, selections, destinations and Stop choices remain local.

## Private conversations

A private slot is a fresh random `u64` above 255, with revision 1. It never carries `retired`. A private withdrawal uses the same slot, revision 2, `file: null` and the same `audience` under `hub-file`. Reject any mismatch between slot range and audience presence. Bind the signed audience to this server and the publishing device. It contains both devices in a pair or all 3–10 devices of a fixed private group, sorted by raw public key bytes without duplicates. Require a valid private group for three or more keys.

For a pair, check current permissions and the peer’s package capability before sending. For a fixed group, check every member’s grant. The [queued group delivery extension](chat.md#optional-group-delivery) allows the card to reach offline members later. Negotiate package support with each connected recipient before exchanging the catalog or file data. The reference client stages the local index on disk before requesting the chat message. A staged offer without a writer acknowledgement is never advertised or restored as an active source. Recheck before committing the chat message. Send the following two lines as a `say` or as the text of a queued group message, with the private slot as message ID.

```text
📎 <title>
manga://pv/<slot as 16 lowercase hexadecimal digits>/<decimal file count>/<decimal total bytes>
```

The second line is an internal reference. Never hand it to an external URL opener, use it as a bearer token or fetch data based on the message alone. Match the authenticated author, slot and exact conversation to a verified package. Display the current signed metadata when available. Require explicit file and destination confirmation. A local history clear leaves the transfer controls available. An author removing the live card for everyone also retires the offer.

Only a member of the signed set may cache or advertise the package. Check both endpoints against that set and current access before announcing, sending an index page or a withdrawal, reporting availability, accepting a request or returning a block. The server owner has no special read right. Members who have verified data can serve other authorized participants even after the publisher leaves. Keep the private catalog separate from the server catalog and other conversations. Manga suspends transfers for a hidden group when a participant is locally blocked. A participant going offline still allows the other group members to exchange verified data.

## Pieces and availability

A piece is 524,288 bytes except for the final piece. Let `N = max(1, ceil(size / 524288))`. The empty file has a single zero-length piece. Indices start at zero. All offsets into the file use checked wide arithmetic. There is no chat-style payload ceiling. The destination filesystem, device space and representation of `size` still apply.

A `have` frame carries `id` and `parts`, describing this connection only. Null retracts availability. An object gives counts of verified contiguous pieces at the beginning (`front`) and end (`back`) plus a boolean `seed`.

- A seed shares the complete verified file with `front = N`, `back = 0` and `seed = true`.
- A downloading peer has `seed = false` and `front + back < N`. Two zero counts indicate a peer waiting for its first piece.
- The union of available pieces is complete when the maximum front count plus the maximum back count covers N. Two peers may therefore cover the file even with no seed. The counts describe availability claims, never integrity.

Offer a signed listing before reporting its parts. Update availability during transfer and when pausing, finishing or stopping. Do not persist live counts. A peer can serve the verified pieces it has during an active download. Manga 2.4 automatically seeds each newly verified download while the application and membership are active. Stop retracts availability for that file or the chosen batch and persists across restarts, metadata edits and changes to other files. Resuming a download must respect that decision. Re-enabling upload requires an explicit action. Keep previous explicit sharing choices when upgrading.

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

The [Python fixture](../../examples/python/README.md) downloads a two-piece file in reverse order and returns a different two-block file. It then negotiates package support, checks a signed index and retrieves one selected member. Rust checks that its completed copy survives withdrawal. Run the [conformance commands](conformance.md) or just the hub fixture.

```sh
cargo build --locked -p peer-rooms --example hub
python examples/python/hub.py
cargo test --locked -p peer-rooms --test hub
```

To interrupt an active download on a private loopback relay and confirm that the same transfer resumes after restart, run the relay integration test. It checks the route on both devices throughout the outage.

```sh
cargo test --locked --manifest-path mesh/relay/Cargo.toml --test route_privacy hub::
```

Each optional large-file test writes more than 8 GiB of temporary data. Use a volume with enough free space and run serially. The other command checks the full 4,096-member catalog limit.

```sh
cargo test --locked --release -p peer-rooms --test hub beyond_four_gibibytes -- --ignored --test-threads=1
cargo test --locked -p peer-rooms --test hub maximum_file_count -- --ignored --nocapture
```

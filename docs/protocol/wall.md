# Optional server backgrounds

Draft 2 clients can exchange a gallery of approved photos, a presentation selected by the server owner and private photo suggestions. This extension is independent of avatars, voice, the soundboard and the device's private channel backgrounds. The reference application never uploads an existing private background on upgrade, import into the local editor or server join.

## Capability

After authenticated admission, send a `ping` with nonce `7229534562147119154` (the eight ASCII bytes `dTwal002`, big-endian). Both sides must send this offer on the current link before exchanging `wall` operations. A `pong` is only a response. Discard the capability, inventories and requests on link closure. A draft 1 `dTwal001` ping does not negotiate private withdrawals or any draft 2 gallery operations. Clients without this capability keep their local backgrounds.

Require two valid permits for the current server and an overlapping channel scope. Recheck permissions for each transfer. All photos belong to this server. Another server must never be a source or a destination, even for an identical file.

## Frames

The control object has `t = "wall"` and a `frame` with exactly the fields for its `kind` in [WallFrame](schema.json). Integers are unsigned. Request IDs, proposal serials and catalog revisions are positive unless otherwise specified.

| Kind | Other fields | Scope |
| --- | --- | --- |
| `catalog` | `update:Signed` | Anyone may relay the unmodified owner-signed `WallGallery` |
| `have` | `revision:u64, available:u32` | Bit mask of verified copies in this exact catalog |
| `propose` | `serial:u64, image:WallFile` | Submitter to owner only |
| `withdraw` | `serial:u64` | Submitter to owner only, cancel one exact private submission |
| `review` | `seen:u64, pending:[u64]` | Owner to the corresponding submitter only |
| `get` | `request:u64, hash:digest, serial:u64` | Public copy if serial is zero, private proposal otherwise |
| `chunk` | `request:u64, offset:u32, data:base64url` | Response to a specific requester on the same link |

A `WallFile` is the pair `hash` and `size`. The hash is the [SHA-256 digest](encoding.md) of the exact JPEG bytes encoded as unpadded base64url. Size is 1 to 1,048,576 bytes. Both dimensions are 1 to 2,560 pixels. Strip camera metadata before sending and reject EXIF on receipt. Never include source file names or paths. Verify the declared length, digest and full bounded image decode before use, storage or redistribution.

## Private review

Keep at most 12 pending entries. A submitter stores a strictly increasing serial and a local outbox, independent of the public catalog. On a direct authenticated link with the owner, wait for a `review` and propose the oldest serial higher than `seen`. The owner learns the submitter from this link. A nonzero-serial download requires the exact serial and digest in that submitter’s private outbox and a request made by the owner. A helper can never fetch or supply a private submission.

The owner persists the received file, its submitter and the highest received serial for that device before acknowledging. Reply with `seen` (initially zero) and at most 12 strictly increasing `pending` serials for that submitter alone. At or below `seen`, remove any proposal missing from that list. Higher serials stay queued. Reconcile on reconnect so a rejected proposal cannot silently reappear. Until approval, keep these identifiers, bytes and review decisions off all public inventories.

Approving a proposal adds its file to the signed gallery and leaves the current display alone. The owner can also add a photo directly. Rejecting a proposal only changes private state. Multiple identical photos need one public entry. Publish a change only after the owner's local checkpoint succeeds.

### Withdrawing a pending submission

A submitter can withdraw their own pending photo. Serialize requests with the local store. Before sending a proposal, checkpoint its serial as potentially announced. An unsent photo can be removed locally without informing anyone. For a potentially announced photo, persist a private withdrawal containing just its serial when removing the pending entry. Stop serving its private bytes and discard any unreferenced file. Resubmitting the same file uses a **new** serial.

Send `withdraw` only over the submitter’s authenticated link to the owner. The frame never names a sender, file, digest or other device. Use the same strictly ordered outbox as `propose`. Wait for a private `review` before sending anything, then send the lowest outstanding serial, including withdrawals for serials the owner still lists. Keep at most one unacknowledged withdrawal per author on the link. Retry unconfirmed withdrawals after reconnect. A migrated draft 1 journal treats all its pending proposals as possibly announced.

The owner checks the current permits and infers the author solely from the authenticated connection. Cancel only a matching transfer or private entry of that author. Update their serial cursor with the maximum of `seen` and the withdrawal serial, even if the file never arrived. Keep the cursor and the queue in the same atomic checkpoint. A late chunk or replayed proposal for that serial must not recreate the entry. Send a new private `review` once the checkpoint succeeds. The submitter clears its durable withdrawal only when `seen` reaches the serial and `pending` excludes it. A failed write retains the outstanding request. A missing connection delays confirmation and cannot guarantee that review will stop.

The first decision committed by the owner wins. A withdrawn entry cannot be approved. A withdrawal received after approval, rejection or public removal leaves the catalog, slide order and revision unchanged. Other people's entries and a separately approved copy with the same digest remain valid. No withdrawal can erase copies already obtained by another device.

## Catalog and display

Verify the [signature](encoding.md) under the server key with label `wall-gallery` and a maximum raw document size of 8,192 bytes. Validate the decoded fields before accepting a higher revision.

| Field | Validation |
| --- | --- |
| `server` | This server's public key |
| `revision` | Strictly greater than the stored revision, initially zero |
| `images` | Up to 24 distinct approved `WallFile` entries in inventory order |
| `display` | Null for per-device choices, otherwise a `WallDisplay` |

A `WallDisplay` lists one still or two to twelve distinct `slides` in playback order. Each is an approved digest or a bundled `manga`, `aurora`, `farol` or `vale` preset. The interval `seconds` is one of 5, 10, 30, 60 or 300. The overlay darkness `shade` is 0 to 70 percent. `since` is the positive Unix timestamp in milliseconds of the start of slide zero. Select the zero-based index `floor(max(0, now_ms - since) / (1000 * seconds)) % len(slides)`. Manga adjusts presentation time using a direct [owner clock estimate](sessions.md#private-peer-discovery), retaining this estimate until session end if the owner disconnects. Clocks can still differ. Do not use their timestamps to decide catalog authority or freshness.

A new catalog fully replaces its predecessor. Stop advertising, displaying and serving revoked photos. Discard obsolete in-flight requests and remove the public file reference. An independent local reference can still keep the underlying bytes. If the current slide is removed, the owner advances to its successor or sets `manga` when none remain. An explicit null display restores private choices. Retain the signed revision even when all photos are removed. Disconnected peers learn the change upon receiving a newer signed snapshot. Revocation cannot erase independent copies already made by recipients.

## Distribution

Send the latest signed catalog on reconnect or revision change. In `have`, bit zero is the first gallery entry. Use the low 24 bits only and advertise just verified local copies. Send a new inventory after a download or removal. A receiver can learn the current gallery and retrieve every available file from helpers without a live link to the owner or original uploader.

Request only missing files present in the same signed revision. Prioritize the visible slide. Use a new request ID per attempt. Send contiguous chunks of 12,288 decoded bytes with a possibly shorter final chunk, starting at offset zero. The receiver matches source, request, scope, digest, contiguous offset and expected remaining length. Ignore stale transfers. After disconnect, source withdrawal or 12 seconds without progress, discard the buffer and retry an eligible source from the beginning.

The reference client keeps one active download, one upload per link, at most two chunks per maintenance tick and one every 200 ms during a call. Congested voice and control links defer background uploads. The default landscape is visible until an approved copy arrives. A private outbox can wait for the owner indefinitely. A newly admitted device still needs the normal [admission](admission.md) procedure.

[Cross-language vectors](../../mesh/tests/vectors.json) include all seven frame kinds, a signed presentation and a complete JPEG. The tests in `mesh/tests/wall.rs` cover private review, offline distribution, storage errors and revocation.

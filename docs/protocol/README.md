# dTalk protocol

**Draft 2 · Experimental**

dTalk defines how independent clients exchange messages, voice and live video in small peer-to-peer groups. Manga for Windows and Linux is one implementation. A compatible application may use any language or user interface. The Rust crates, Python client and public fixtures in this repository implement the same wire format. The desktop's older FX1 and FX2 calls use a separate protocol. Draft 2 requires authenticated Noise XX over both TCP and QUIC. It uses new room invitations (`P2P2-`), reconnection codes (`P2PR2-`), transport labels and public test vectors. See [migration, local trust and privacy](../network-privacy.md).

A **server** is a signed group of channels. A **device** is a signing key for exactly one server. A **member** has an owner-signed permit for all channels or one channel. A **link** is a mutually authenticated connection between two devices. The room ID in a packet designates a channel within that server. No public room list, global membership table, account service, tracker or elected media server is required.

The first device creates a server, picks its policy and signs a directory. The owner admits each new device. Members exchange signed contacts over their existing links. Once linked, peers send voice and control directly to each other at the application layer. Video can use one consenting helper per path. An Internet transport may relay the encrypted traffic underneath those links. An owner going offline leaves existing links and permits in place.

## Reading order

1. [Encodings and trust](encoding.md) describes the data types and signature inputs.
2. [Transport profiles](transports.md) defines two mutually authenticated ways to carry the same frames.
3. [Admission and access control](admission.md) describes invitation, membership and directory objects.
4. [Discovery and sessions](sessions.md) covers the connection state machine, contact exchange, [optional soundboard](sessions.md#optional-soundboard), [server backgrounds](wall.md) and recovery.
5. [Chat replication](chat.md) covers histories, edits, deletions, reactions, private messages, [queued group delivery](chat.md#optional-group-delivery) and [optional file transfers](chat.md#optional-file-transfer).
6. [File hub](hub.md) covers single files, multi-file packages, selective downloads, private transfers, automatic seeding and withdrawal.
7. [Real-time media](media.md) describes audio, video, signed ciphertext and forwarding.
8. [Implementation and verification](conformance.md) explains interoperability tests, capabilities, security limits and versioning.

Use the [machine-readable schema](schema.json) to check control objects and decoded documents. The [public test vectors](../../mesh/tests/vectors.json) include **all 44 control operations**, [file listings and proofs](hub.md), [private groups](chat.md#optional-private-groups), [shared pins and additional emoji](chat.md#optional-channel-feedback), a [signed profile photo and its removal](sessions.md#optional-direct-profile-photos), [cache exchange](sessions.md#optional-profile-photo-cache-exchange), [background approval and transfer](wall.md), deterministic Noise exchanges for both transports, a 10 ms Opus payload and an encrypted H.264 keyframe. The [reference client](../../examples/python/README.md) runs independently of the Rust libraries.

## What to implement first

Start with two devices on loopback and the isolated transport. Pin the server key from a trusted invitation. Send `enroll` exactly once on the new link, verify `grant` and persist the private identity and public authorization together. Send `hello` on that same link. Wait for `welcome` before sending ordinary application traffic.

A minimal text client can remain in room zero for presence, send `have` for its authorized channel and answer `ping`. Add signed history, peer discovery and redial before relying on owner-independent operation. Add Opus before enabling the microphone. Advertise `watching` only after implementing the protected video path. Never advertise assistance that the user has not enabled.

The words MUST, SHOULD and MAY express mandatory, recommended and optional behavior in this draft. A MUST takes precedence over the reference client's implementation choices. Any deviation between a fixture and the normative text is a conformance bug and should be reported with a synthetic reproduction.

## Profiles and privacy

| Server policy | Transport | Permitted video help |
| --- | --- | --- |
| `isolated` | Selected private IPv4 interface, TCP and Noise | None |
| `hybrid` | Iroh QUIC with Noise XX, direct or via relay according to local policy | Watching members in the same voice channel |
| `community` | Same Internet transport | Watching members and consenting non-viewers in the same voice channel |

Hybrid is the default server policy. The Rust library defaults to `never`. The Manga desktop client defaults to `viewing` for new choices, preserves saved settings and applies the server ceiling. A viewing volunteer can forward the [selected screen](sessions.md#optional-screen-selection) only. Local diagnostic recording starts disabled. A server policy is a ceiling. An isolated endpoint MUST NOT construct a public endpoint or perform relay discovery. If a local user disallows Internet access to an Internet server, the client MUST stay disconnected. A client MUST NOT silently switch to a more permissive transport.

A community helper is still an authorized member of **this** server. The protocol has no cross-server forwarding, shared identity, public device index or global search. Participants may learn addresses, timing, approximate traffic volume and the existence of other permitted participants. Even on a private server they can copy information they legitimately receive.

## Availability contract

Known members can reconnect without the owner when they can reach a cached, authorized peer or exchange a fresh signed contact. A participant may remain alone in a channel. If everyone closes the app, protected local state survives and there is no active call. A new member needs a reachable owner. A disconnected component cannot learn a new revocation until a signed update reaches it.

The application can keep a call running after a member departs. The departing device's media ends with it. Losing a helper can cost one path change and a wait for a keyframe. Losing the only route into an isolated network can split the group. These constraints apply even when users have valid invitations.

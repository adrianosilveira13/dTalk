# dTalk libraries for Rust

Build a draft 2 client without the desktop shell. The `peer-rooms` crate owns transport, authentication, peer discovery, voice, video distribution, history and optional diagnostics. Its sibling `room-model` defines local commands and events. The code depends on neither the Windows GUI nor FFmpeg.

## Run a room locally

Install a Rust toolchain supporting edition 2024 and the versions in the lockfile. This release was tested with Rust 1.100.1. Run in the workspace root.

```sh
cargo test --locked -p peer-rooms
cargo run --locked -p peer-rooms --example quickstart
```

The example uses three synthetic devices on loopback. Two remain connected and exchange signed text when the owner exits. No public endpoint, camera, microphone, real screen or saved account is involved. The first build may fetch Cargo dependencies.

Read [the protocol](../docs/protocol/README.md) for the complete wire contract, [the Python example](../examples/python/README.md) for a second implementation and `examples/quickstart.rs` here for the Rust API.

## Embed the engine

Add `peer-rooms` as a path dependency on the `mesh` directory and keep `protocol` alongside it. Import application types through `peer_rooms::model`. A program using the Rust API never needs to deserialize remote commands itself.

1. Use `Device::create` with a name, icon, policy, channels and profile, `Device::join` with a verified `Invitation`, or `Device::restore` with a decrypted snapshot.
2. Call `Device::configure` with an explicit private adapter and personal choices. The default isolated address is loopback. For Internet use, ask for consent before starting an endpoint. Each identity belongs to exactly one server.
3. Call `start(vault)`. The returned `Node` has bounded channels. `control.view()` gives current state. Drain `control.notices` and `rx` continuously, including while waiting for readiness. A successful return from `start` only means the background thread started.
4. Send local `Client` commands via `Node.tx`. Use `Client::Join` to change focus or enter voice. Send `Client::Status` before any mic packets. Render received `Packet::Control` events, play `Packet::Audio` PCM and decode `Packet::Video` H.264/FLV according to the media specification.
5. Submit capture as little-endian signed PCM16 at 48 kHz in 10 ms blocks. The microphone is mono, program audio stereo. The engine encodes Opus. For video use `flv::Reader` with a video-only FLV source. The embedding client is responsible for user consent and capture, codec, buffering and playback.
6. Owners can issue one-time or reusable `Command::Invite` credentials. Receive the code via `Notice::Invitation` and deliver it privately. Use `View::recovery_code` and `Command::Reconnect` between existing authorized devices.
7. Use one actor and one exclusive writer per local identity. To close a room in a live GUI, request `Command::Shutdown` and poll `control.is_stopped()` before reopening the same identity. This waits for final vault writes without blocking other rooms. Use `control.shutdown()` for a bounded wait on application exit.

Keep the local server list keyed by `Summary.server`. Names can change or collide. Store a protected summary with each encrypted device so the list can be shown offline without unpacking the full history. A pending invitation only becomes a saved membership on the first successful `Vault::store`. Restore the selected room on demand. Run background receivers even when their page is hidden. Manga uses one microphone owner at a time and separates browsing a room from joining its voice channel.

For [direct profile photos](../docs/protocol/sessions.md#optional-direct-profile-photos), submit `Command::SetPhoto(Some(Photo::from_png(bytes)?))` once the view is ready and whenever the selection changes. Pass `None` to withdraw it. Reload the chosen image on every start. A snapshot stores only signed versions and hashes. The author must opt in again through the application before the engine announces the saved choice.

Read verified thumbnails from `RosterMember.photo`. Implement `Vault::photo_cache` for optional server-scoped storage and `Vault::download_photos` to set the initial preference (default on). `Command::DownloadPhotos(false)` stops new downloads while keeping local copies and processing signed removals.

The [cache exchange extension](../docs/protocol/sessions.md#optional-profile-photo-cache-exchange) lets a verified contact supply a missing thumbnail while its author is offline. Set `Vault::share_cached_photos` before startup and use `Command::ShareCachedPhotos(bool)` at runtime. Sharing defaults to enabled and is independent of downloading or publishing your own picture. The engine checks the original author's signature, the current revision and all three grants. It shares only verified thumbnails for this membership. These operations leave chat messages unchanged.

Use `View.roster` to display members, including offline devices. The optional [roster and idle extension](../docs/protocol/sessions.md#optional-member-list-and-idle-status) keeps display records separate from signed contact routes and owner-only `View.members`. Use live `Server::State` contacts for private conversations. Call `Command::Away` on an activity change or provide a nonblocking idle probe to `Device::start_desktop` for one-second sampling.

Joining voice leaves the incoming screen unselected. For the current voice room, list `Room.broadcasts` and send `Client::SelectScreen { room, screen: Some(broadcast.screen()) }` to watch one of them. Pass `None` to stop viewing while keeping voice and any local publication. Use `Room::selected()` to resolve the current subscription. Forwarding in `Help::Viewing` follows that one subscription. The stream number is scoped to the publisher. See the [screen-selection extension](../docs/protocol/sessions.md#optional-screen-selection).

On Internet servers set `Choices { relay_only: true, ..Default::default() }` in `Device::configure` to disable direct paths from the outset. This preference defaults to false and applies per device and server. Isolated mode rejects it because LAN traffic is always direct. A live `Command::Configure` cannot change transport policy. After explicit consent, shut down the old session, wait for `is_stopped()`, restore with the correct `RelaySet` and exclusive writer, and call `device.set_relay_only(enabled, &mut vault)?` before reopening. Failure keeps the old policy. Avoid reopening with a broader policy if a write fails. `Device::configure` refuses to drop an existing relay restriction by accident. The relay can observe endpoints, timing and volume. See [network privacy](../docs/network-privacy.md).

Read `View.security.relay` for the relay requirement and `View.links` for actual selected paths. The four relay states are `NotRequired`, `Connecting`, `Connected` and `Unavailable`. A connection in progress may have a pending path. Never infer direct connectivity from a pending status. A device requiring a relay suspends peer traffic on a relay outage and resumes only on an allowed route.

For verification compare all eight groups from `verification_code(view.info.server, view.device, remote)` using a separate trusted channel. Store a successful comparison with `Command::VerifyDevice { device }`. For a selected contact, use `Command::ReconnectDevice { expected, code }`. A different, valid key becomes a pending entry in `View.security.changes` and remains paused. The generic `Command::Reconnect` cannot bypass this hold. `View.security.failed` identifies known devices with failed protected sessions. Names and short IDs never pin identities. `Command::BlockDevice` and `Command::UnblockDevice` affect only this member's local trust. `Client::Kick` is the owner's server-wide authorization change.

Implement `Vault::store` as a protected, atomic replacement. Its bytes contain a private key, membership, contacts, signed history and potentially invitation hashes. Protect the summary too. Never log raw snapshots, offers or private media. `Ephemeral` deliberately throws state away and is suitable for disposable examples. For recording, persist only the typed `metrics::Report` when explicitly enabled. `checkpoint` may queue the newest periodic snapshot. `record` persists a complete snapshot at a manual mark and on normal shutdown. Finish pending work before committing a newer snapshot. Honor `discard_recording` on opt-out and prevent late writes from recreating the file.

To keep periodic chat saves off the media thread, return an independent handle for the same storage from `Vault::background_writer`. Only its `store` method will be used. The engine holds at most one outstanding history snapshot and reports pending work through `View.saving`. It waits for that writer before a synchronous grant, route publication, administrative commit or exit. Later changes are included in the next snapshot. A failure marks the current state for retry. Metric operations may run concurrently with the history writer. The default implementation uses synchronous storage. Wipe sensitive caller-owned buffers after use, including any obtained directly from `Device::snapshot`.

Use `View::is_owner()` to decide whether to display server administration controls. It checks the active device identity against the server owner while the view is ready. The engine also checks permissions when processing administrative commands.

Use `Command::Forwarding`, `Command::UploadLimit`, `Command::SessionLimit` and `Command::Metrics` for individual live changes. They preserve other changes that are still in the command queue.

For live troubleshooting, `View.links` gives the observed path and latest round-trip sample for each local connection. Use the monotonic `View.sampled_at` difference when calculating rates across two snapshots. `View.video_upload_kbps` counts each protected video copy queued by this device, excluding transport overhead. Each optional `LinkInfo.video` edge gives the current inbound or outbound assignment relative to this client. A helper and a transport relay are independent. The assignment may precede media delivery and stays out of exported reports. Use `Command::CheckLinks` with at least two other voice participants to populate `View.check` with the count of mutual contact advertisements. Treat it as a temporary hint. See [private discovery](../docs/protocol/sessions.md) for the limitations.

Use `control.decoded_frames()` to obtain a thread-safe observer. At decoder creation bind it to the current broadcast with `for_stream(room, publisher, stream)`. Call `completed()` for each decoded remote image, even when a window is minimized. Exclude local previews. Supply process-level observations with `Command::Observe` and leave `displayed_delta` at zero when using the counter. A decoder restart does not reset the session total. The engine subtracts the baseline taken on opt-in. While recording, it measures the maximum time to first completion after a new viewing subscription and the longest interval between consecutive decoded images from the same source. Only elapsed milliseconds enter the report. A wait without a completion has no observation.

### Optional server file hub

Implement `Vault::hub_store` to opt in to the [file hub](../docs/protocol/hub.md). Give each server and device its own private directory for hash indexes and an atomic protected checkpoint. The checkpoint contains local paths and user decisions. Exclude these files from recovery exports. The default vault has no hub. Files are streamed from user-approved paths independently of chat attachments and ordinary membership snapshots.

Use `hub::Selection::inspect` for a legacy single file. For files and folders, call `hub::Batch::inspect` off the UI thread. Show the relative paths, ignored entries and duplicates before submitting the selected entries and `hub::Details` with `Request::PublishBatch`. For a private transfer, bind the device keys with `Audience::new` and use `Request::PublishPrivate`. This requires all recipients online with package support. Read the private catalog with `view.hub.conversation(&audience)`. Keep the chat card and the private catalog scoped to that exact conversation.

Submit requests through `Controller::hub`. The initial reply accepts or rejects the command. Observe `View::hub` for publication progress, live providers and completion. Use `Request::Choose` with the complete selection and a destination directory. Confirm before removing unfinished files from the selection. The engine can offer verified pieces during transfer. Each new verified download becomes a seed automatically. Use `Request::Seed { id, enabled: false }` to stop one file or `GroupAction::Seed(false)` for a whole package. An explicit Stop survives restarts. Only the publisher can withdraw a listing. Call `hub::discard_partials` only on an authenticated, stopped local checkpoint when permanently removing a membership.

The two-way fixture in `examples/hub.rs` uses synthetic files and an ephemeral vault. Run `cargo test --locked -p peer-rooms --test hub` for multi-member cases and [Python conformance](../examples/python/README.md) for a second implementation.

### Optional rate adaptation

At the publisher read `control.video_pressure()` or `View.video_pressure`. This is a local hint for the current stream. No new wire message is required. `admitted_kbps` estimates the rate the application could queue for a single copy between failed enqueue attempts. It excludes transport overhead. The estimate can differ substantially from available bandwidth. The engine requires sustained pressure on a strict majority of immediate recipients and recent contact with those peers.

If the publisher enabled automatic quality changes, call `pressure.lower_target(current_stream, quality, current_kbps)`. For a returned `Some((next_quality, kbps))`, choose an encoder setting within those limits and use `Client::Start` with `replace: Some(current_stream)` and a fresh nonzero stream ID. Discard stale hints and check the current broadcast before opening a new encoder. Honor a stop request while a change is pending. Preserve the selected capture target and permissions. Start the replacement with codec configuration and a keyframe. The new stream requires its own plan. Microphone traffic continues independently.

The reference desktop waits at least three seconds per encoder and never raises bitrate automatically. Clients can ignore advice for manual settings. See the [network lab](../tests/network-lab/README.md#constrained-upload) for a two-rendition implementation.

### Custom relay infrastructure

For a client with more than one network, use a separate `RelaySet` per trusted configuration. `RelaySet::default()` uses the public map. Enable the Cargo feature `custom-relays` for private credentials. Verify a user-supplied `P2PN1-` secret with `RelayCredential::parse` and confirm `url()` and the full `id()` through a trusted channel before saving the credential in protected storage. Distribute it separately from room invitations.

```rust
use peer_rooms::{Device, Invitation, RelayCredential, model::Profile};

fn join_private(approved: RelayCredential, code: &str, profile: Profile)
    -> anyhow::Result<Device>
{
    let relays = approved.into_relays();
    let offer = Invitation::parse_on(code, &relays)?;
    relays.join(offer, profile)
}
```

Use the same set for `relays.create(...)` or `relays.restore(snapshot)`. For a saved room, choose the approved set by `Summary.network`. Reject unknown or mismatched bindings. Each device retains its relay map, TLS roots and any access token for the lifetime of the session. Clones share immutable configuration. Reopen affected rooms after rotating a secret. Isolated rooms do not use Internet relays.

An existing single-network client can still call `install_relay_profile` **once per process**, before using the `Device` constructors or `Invitation::parse` for Internet offers. Stop startup on failure. This profile applies to those compatibility entry points. Explicit relay sets remain independent.

```rust
fn configure_relays() -> anyhow::Result<()> {
    // Replace the documentation host with an operator-controlled Iroh relay.
    peer_rooms::install_relay_profile(
        &["https://relay.example.org./"],
        Vec::new(),
    )
}
```

The list replaces the default relay map. Supply 1–16 unique canonical HTTPS URLs, with the final DNS dot and trailing slash where appropriate. Leave the second argument empty for the default TLS roots. To use a private trust store, supply DER-encoded roots. A nonempty list replaces the normal roots for these endpoints. Keep TLS validation enabled. Do not pass strings or certificates supplied by remote participants. Manga also supports the [private relay operator](../mesh/relay/README.md) profile.

For a private relay, `Invitation::relay_hint` can narrow the search by matching `RelayCredential::matches_hint`. Reject ambiguous matches. Use `Invitation::parse_with_relay` to preview an offer against a locally trusted credential. A change to its bearer token preserves the network ID. Keep each credential out of process arguments and exports.

The [network lab](../tests/network-lab/README.md) shows both sides of this setup, including a transient relay with one local trust root. For diagnostics, compare `voice_interval_max_ms` with `voice_gap`. The latter skips long discontinuities. Each change between two observed paths on a single QUIC connection contributes to `path_to_relay` or `path_to_direct`. Both counters exclude a connection's initial path.

## License

The portable crates, example clients, network lab, protocol schema scripts and English protocol documents are provided under the [MIT license](../licenses/Protocolo.txt). The original Windows client code is also available under MIT in the full repository. Third-party components, fonts and artwork have separate terms. No public registry publication or maintained relay capacity is implied.

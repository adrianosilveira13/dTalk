# dTalk

**dTalk is an open peer-to-peer protocol for small groups to talk, exchange messages and share a screen.** You can implement it in any language that supports the chosen transport and media formats. This repository includes a Rust library, Manga for [Windows](docs/windows.md) and [Linux](docs/linux.md), and a second implementation of the isolated profile in Python.

[Read the protocol](docs/protocol/README.md) · [Run a local demo](#run-a-local-demo) · [Build a client](docs/implementing-a-client.md) · [Download Manga for Windows and Linux](https://github.com/adrianosilveira13/dTalk-releases/releases/latest)

**Draft 1 is experimental.** The protocol has not had an independent security audit. The draft version, Rust crate versions and desktop release number evolve independently.

## Run a local demo

Install a current [Rust toolchain](https://rustup.rs/) with Cargo and a C compiler. The demo uses loopback and disposable identities. It needs no microphone, camera, account or public relay. Cargo may download dependencies on the first build.

```sh
git clone https://github.com/adrianosilveira13/dTalk.git
cd dTalk
cargo run --locked -p peer-rooms --example quickstart
```

Three devices join a room. The owner leaves. The two remaining devices exchange a signed message over their existing connection.

```text
Three clients connected
Two members exchanged a signed message after the owner left
```

Read the [demo source](mesh/examples/quickstart.rs) or [test the Python client against Rust](examples/python/README.md).

## How rooms work

An owner creates a signed group of channels and admits devices by invitation. Each device has its own key for that group. Peers exchange signed contact details so that members can reconnect to a reachable peer even when the owner is away. The owner must be reachable for first admission. A call ends when everyone leaves.

| Profile | Transport | Who can help forward video? |
| --- | --- | --- |
| Isolated | Private IPv4, TCP and Noise | Nobody |
| Hybrid | Iroh over QUIC with relay fallback | A consenting viewer in the same channel |
| Community | Same as hybrid | A consenting channel member, including a non-viewer |

A transport relay can forward encrypted traffic. A volunteer in a channel can help distribute video at the application level. These roles are independent. Participants may learn each other's IP addresses. A disconnected peer can only enforce a revocation after it receives the signed change. See [security boundaries](docs/protocol/conformance.md#security-boundaries).

## Choose a starting point

| Goal | Start here |
| --- | --- |
| Implement dTalk in a new language | [Wire specification](docs/protocol/README.md), [JSON Schema](docs/protocol/schema.json) and [public test vectors](mesh/tests/vectors.json) |
| Embed dTalk in Rust | [Library guide](mesh/README.md), [network engine](mesh/src) and [local data model](protocol/src/lib.rs) |
| Study a second implementation | [Python text, voice, video and reconnection fixtures](examples/python) |
| Fork the desktop application | Manga for [Windows](docs/windows.md) and [Linux](docs/linux.md), [fork checklist](docs/implementing-a-client.md#distribute-a-fork), [UI](src/ui), [media](src/media) and [platform integration](src/platform) |
| Operate a relay or test connectivity | [Self-hosted relay](mesh/relay/README.md) and [network lab](tests/network-lab/README.md) |

The wire specification defines interoperability. A client can have its own branding, user interface, storage and distribution channel. The Python examples cover outgoing isolated sessions. Support for a device depends on the networking, cryptography and codecs available on that platform.

## Build the Linux client

Manga can also run natively on Linux x86-64. The experimental build targets Bazzite with Plasma, Wayland and PipeWire. Run `cargo run --locked --bin moxim` for development or `./scripts/build_linux.sh` to create a release folder and archive. See the [Linux build and testing guide](docs/linux.md) and [Portuguese desktop instructions](docs/pt-BR/linux.md).

## Build the Windows client

<img src="assets/manga.png" alt="" width="68" align="right">

**[Manga](docs/windows.md)** is the dTalk reference client for Windows 11 x64. It brings voice, text chat and screen sharing together in one native window. The application and bundled guide are in Brazilian Portuguese. The [English walkthrough](docs/windows.md#run-two-devices) explains the controls.

[![Manga home screen with controls for creating a server or joining by invitation](docs/manga.png)](docs/windows.md)

With Rust, the Windows SDK and Visual Studio C++ build tools, use a developer PowerShell at the repository root.

```powershell
cargo build --locked --release --bin moxim
```

In Manga 1.20.0, any member can submit a [server background](docs/windows.md#voice-channel-backgrounds) for approval. The owner can apply a single picture or a slideshow for everyone, or allow personal backgrounds for each channel.

Click a [Soundboard](docs/windows.md#soundboard) tile to play a sound in the call. Repeated clicks overlap. Pause or resume your copies with the upper-left control and use the headphones for a private preview. A member who has a verified copy can supply it to a newcomer even while the uploader is offline.

Manga turns on the microphone when you join a [voice channel](docs/windows.md). Look for **Microfone ligado** next to the participant count. Click it or press **Ctrl + Shift + M** to mute. Returning to the same call preserves your choice. Push-to-talk and deafening still take precedence.

Manga lists [connected, idle and offline members](docs/windows.md#channels-and-members) in each server. Select a connected person to open a private conversation without leaving the call. Windows activity in any app keeps you online. Five minutes of inactivity changes your status to **Ausente**.

Choose whether to [share your profile photo](docs/windows.md#profile-photos) with authorized peers. Only a signed reference and a small, verified thumbnail travel over the link. Authorized members can supply verified copies while the author is offline. Control automatic downloads and [cache sharing](docs/windows.md#storage-and-privacy) independently on this PC. Photos saved in 1.15.0 stay private until you opt in.

[Noise isolation](docs/windows.md#microphone-noise-isolation) reduces wind rumble before voice encoding. Right-click a participant under **Membros** and turn on **Reduzir vento** to clean up that person's voice locally, even if they use an older client.

The desktop app shares one [adaptive forwarding limit](docs/windows.md#personal-network-settings) across all open servers. By default, volunteers can use up to 50% of estimated available upload. Change the percentage or choose **Sem limite**. The separate session data quota also supports **Sem limite**. New memberships default to unlimited data and existing quotas stay in effect. Congestion can temporarily reduce or suspend relaying to protect the call.

Use the [gallery of live window and display previews](docs/windows.md#choose-a-screen) with app icons, search and independent sound controls. Sound starts on for new window and screen shares. The channel list, chat and members slide into view using the Windows motion preference. Several people can share at once. Select one screen from the centered strip and switch without leaving the call.

Closing Manga with **X** or **Alt + F4** keeps voice and sharing active in the Windows notification area. Click the tray icon to restore the window. Right-click it and choose **Sair do Manga** to quit and apply a scheduled update.

**Início → Testar conexão** shows [connection estimates](docs/windows.md#connection-check). Internet-enabled profiles on unrestricted networks can run a short Cloudflare test at startup. Isolated servers use local Windows estimates only. You can turn automatic testing off in the same panel.

Only the server owner can open the advanced P2P panel. Each person can set forwarding limits and manage local recording of connection metrics under [Rede e contribuição](docs/windows.md#personal-network-settings). Existing server preferences stay in effect. The [storage settings](docs/windows.md#storage-and-privacy) let you move the server directory.

Manga includes eight [notification sounds](docs/windows.md#notification-sounds) for calls, microphone changes, screen sharing and private messages. Open **Configurações → Sons e avisos** to preview or disable each sound and adjust their volume. The client plays these recordings locally.

For [quick audio controls](docs/windows.md#quick-audio-controls), right-click the microphone next to your profile to select a device and voice profile, adjust your level and see the outgoing signal. Right-click the headphones to select your output and adjust the volume. The central call bar also offers arrows beside both icons. Both levels start at 100% and range from 0% to 200%.

Open [settings](docs/windows.md#settings) with the gear beside the headphones to customize [voice profiles](docs/windows.md#voice-profiles), echo cancellation, automatic gain and [push-to-talk](docs/windows.md#push-to-talk).

Manga reduces background noise on the sending device before Opus encoding. [Compare your microphone with and without isolation](docs/windows.md#microphone-noise-isolation) using a private eight-second sample. The [Windows build and usage guide](docs/windows.md) covers the voice model, FFmpeg requirements, cross-compilation, testing and packaging.

## Windows updates

**Coming from 1.19.0 or earlier?** Close Manga and its guide, then run the [official 1.20.0 installer](https://github.com/adrianosilveira13/dTalk-releases/releases/tag/v1.20.0) manually under the same Windows account. This release changes the key used to verify update manifests. Older installations cannot verify the new channel. Keep your profile and server folders in place.

After this one-time upgrade, the [signed updater](docs/updates.md) checks GitHub on startup and every six hours when idle. It downloads a verified release in the background and installs it on normal exit. **Início → Atualizações** (Home → Updates) keeps your existing preference. Portable copies and Linux packages require manual installation.

Forks can [set up an independent channel](docs/updates.md#set-up-a-channel) or leave updates off. Protocol compatibility is independent of the publisher and signing key.

## Contribute

[Contribution guide](CONTRIBUTING.md) · [File an issue](https://github.com/adrianosilveira13/dTalk/issues) · [Report a vulnerability privately](SECURITY.md)

The dTalk protocol, original source code, Manga client and documentation are available under the [MIT License](LICENSE). See [third-party notices and artwork](NOTICE.md) for separate terms.

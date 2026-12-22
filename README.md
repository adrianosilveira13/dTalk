# dTalk

**dTalk is an open peer-to-peer protocol for small groups to talk, exchange messages and share a screen.** You can implement it in any language that supports the chosen transport and media formats. This repository includes a Rust library, Manga for [Windows](docs/windows.md), [Linux](docs/linux.md) and [macOS](docs/macos.md), and a second implementation of the isolated profile in Python.

[Read the protocol](docs/protocol/README.md) · [Run a local demo](#run-a-local-demo) · [Build a client](docs/implementing-a-client.md) · [Download Manga for Windows, Linux and macOS](https://github.com/adrianosilveira13/dTalk-releases/releases/latest)

**Draft 2 is experimental.** The protocol has not had an independent security audit. The draft version, Rust crate versions and desktop release number evolve independently.

## Manga 2.4.0 · local evaluation

In **File hub → New publication**, add files or folders and describe them with a title, description, category and tags. Search the catalog, mark favorites, inspect availability and choose individual files before downloading. Change a selection or prioritize one file while the rest of the queue runs.

In a direct chat or private group, use **+ → Send files** or drop a folder. For a one-to-one chat the contact needs to be online with Manga 2.4 or later. In a private group running 2.4, the card can wait for each recipient. Downloading a file still requires a participant with the requested data. The private catalog and transfers are restricted to those participants. Both the server hub and private file transfers stream verified pieces without an application size cap per file. A package holds up to 4,096 files with a combined index of up to 1 MiB.

Each verified download **seeds automatically** while Manga has the server open and the file remains in place. Choose **My uploads → Stop sharing** on a file or the package to stop until you enable it again. Stopping preserves your copy. [Try the local preview](docs/pt-BR/avaliacao-chat.md) · [File transfers](docs/windows.md#file-hub) · [Protocol and limits](docs/protocol/hub.md)

## Manga 2.3.0 · published downloads

In the [Soundboard](docs/windows.md#soundboard), add an MP3, WAV or OGG recording and drag the handles or type the start and end times. Preview the selection privately before adding up to one minute to the server. Longer recordings stay on your device. The library keeps pause and resume on the tile and opens individual volume controls on right-click.

Update both devices to 2.3.0 to share files. In **File hub**, search the server catalog by file or member, inspect seeds and peers and share a file from disk. Pause and resume downloads or queue one until the missing pieces return. The [hub](docs/protocol/hub.md) streams independently verified pieces without a per-file size cap. Active downloads can supply verified pieces. In version 2.3.0, seeding after completion requires opting in. Keep the original in place and Manga running until someone else has a complete copy. Chat attachments keep their existing limits.

## Chat and private history

Open a channel or a private conversation to reply in a thread, react, run a poll, record a voice message or share files. Channel messages can include up to four inline attachments at once. Type `/` for commands. Press **Ctrl+K** to start a private conversation and **Ctrl+Shift+F** to search the server. Use **⌘** in place of **Ctrl** on Mac. [Chat controls](docs/windows.md#text-chats) · [Guia em português](docs/pt-BR/primeiros-servidores.md)

**Private history stays on participants’ devices.** Each device keeps up to 1,000 messages per conversation per server. Open the conversation menu to clear your own copy. Saving attachments for offline use is optional. In 2.4 groups a post can wait on the sending device. Any recipient can forward the original message with its per-recipient authentication tags to the remaining members when their devices connect. [Group delivery](docs/protocol/chat.md#optional-group-delivery) Private groups have three to ten fixed members. Update all participants for the new features. [Storage and recovery](docs/local-privacy.md)

[![Manga in a voice channel with three participants, the server bar and room chat](docs/manga.png)](docs/windows.md)

[Windows installer](https://github.com/adrianosilveira13/dTalk-releases/releases/download/v2.3.0/Manga-Setup-2.3.0-x64.exe) · [Windows portable ZIP](https://github.com/adrianosilveira13/dTalk-releases/releases/download/v2.3.0/Manga-Windows-2.3.0-x64.zip) · [Linux x86-64](https://github.com/adrianosilveira13/dTalk-releases/releases/download/v2.3.0/Manga-Linux-2.3.0-x86_64.tar.gz) · [macOS 14+ Apple Silicon](https://github.com/adrianosilveira13/dTalk-releases/releases/download/v2.3.0/Manga-macOS-2.3.0-arm64.dmg) · [Quick start in six languages](docs/quickstart.txt)

**On Mac**, use **Manga → Check for updates** in 2.1.0 or later. For a manual installation, quit Manga and drag the app from the DMG into Applications. This build is ad hoc signed and has no Apple notarization. macOS may block it or ask for Keychain access. Version 2.0.2 requires this manual step. For [in-app updates](docs/updates.md), keep a user-owned copy in Applications. See the [Mac guide](docs/pt-BR/macos.txt).

**Windows update stuck before the download?** Manga 2.3.0 recognizes update records saved before 1.20.0. If your installed copy cannot check for updates, close the guide, quit Manga in the tray and run the [Windows installer](https://github.com/adrianosilveira13/dTalk-releases/releases/download/v2.3.0/Manga-Setup-2.3.0-x64.exe) once under the same account. See [Windows verification](docs/updates.md#windows-verification-fails-before-the-download).

**Upgrading from 2.0.x?** Keep your servers, profile and invitations. On Linux, use **Settings → Updates** from 2.0.1. From 2.0.0, run `bash instalar.sh` in the extracted 2.3.0 folder once to enable [in-app updates](docs/screens/updates-linux.png).

**Coming from 1.x?** Everyone needs a Draft 2 client to reconnect. Existing memberships and retained history migrate under the original operating system account. Owners should replace unused invitations with fresh `P2P2-` codes. Ask for a fresh `P2PR2-` code if you need to reconnect a device.

- Click the active server name or arrow to switch servers. Open the three dots on its row to manage it. Use **Channels** or **Members** on the left. The right side is for room chat. Press **F1** for the six-step tour, keyboard shortcuts and downloads.
- Pick one of [eight color palettes](docs/screens/appearance.png). Panels, menus, controls and the app icon follow the theme. Choose reduced motion or change the language during a call.
- Owners can open **Edit server** to [crop a photo or pick a symbol](docs/screens/server-photo.png). It appears at the top for members using 2.0.1 or later.
- Open **Privacy** to compare device codes over a trusted channel. **Relay only** keeps direct connections disabled if the relay fails. A relay can observe your IP address, timing and traffic volume. See the [protocol limits](docs/protocol/conformance.md#security-boundaries).
- Before changing computers, create a password-protected recovery file. Store the password separately. Restore into an empty profile and use that identity on one computer at a time. See [recovery and storage](docs/local-privacy.md) and [network privacy](docs/network-privacy.md) in Portuguese.
- Open the Soundboard from the call controls or the shortcut beside **Share screen** on the left. Click a [Soundboard tile](docs/screens/soundboard.png) to play immediately. Each click replaces your previous sound. The top-left control pauses or resumes your latest sound. Other people can play theirs independently. Use the headphones for a private preview. A participant with a verified copy can supply it while the author is away.
- Submit a [background](docs/windows.md#voice-channel-backgrounds) to the owner. The owner approves pictures and chooses the shared image, a slideshow or individual backgrounds.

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
| Isolated | Noise XX over TCP on private IPv4 | Nobody |
| Hybrid | Noise XX over Iroh QUIC, with relay support | A consenting viewer in the same channel |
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

## Try the chat with simulated participants

To try a disposable server with two simulated participants, run `cargo build --locked --bin moxim` and `python3 scripts/package_chat_preview.py --run target/debug/moxim` from the repository root on Linux or Apple Silicon macOS. Use `target/debug/moxim.exe` on Windows. Use `bash scripts/build_linux.sh --chat-preview` for an optimized, disposable Linux package. To cross-compile the Windows preview, build the desktop client with `cargo build --locked --profile chat-preview --bin moxim --target x86_64-pc-windows-gnu` and pass `target/x86_64-pc-windows-gnu/chat-preview/moxim.exe --ffmpeg path/to/bin/ffmpeg.exe` to `scripts/package_chat_preview.py`. The packager prints the launcher path.

The preview uses loopback, a test microphone and a fresh temporary profile. Click **Demonstração local → Reabrir offline** to check private history after a restart with both simulated participants offline. Close with X to discard the test profile. To run the automated chat tests, follow the [desktop test instructions](docs/linux.md). See the [Portuguese test guide](docs/pt-BR/avaliacao-chat.md).

## Build the macOS client

For the experimental Apple Silicon build on macOS 14 or later, follow the [macOS build and testing guide](docs/macos.md). Run `bash scripts/build_macos.sh` to produce a locally signed `Manga.app` and a disk image in `dist/`. See the [Portuguese user guide](docs/pt-BR/macos.txt) for installation.

## Build the Linux client

Manga can also run natively on Linux x86-64. The experimental build targets Bazzite with Plasma, Wayland and PipeWire. Run `cargo run --locked --bin moxim` for development or `./scripts/build_linux.sh` to create a release folder and archive. See the [Linux build and testing guide](docs/linux.md) and [Portuguese desktop instructions](docs/pt-BR/linux.md).

## Build the Windows client

<img src="assets/manga.png" alt="" width="68" align="right">

Manga targets Windows 11 x64. See the [walkthrough and build instructions](docs/windows.md) for FFmpeg, the voice model, cross-compilation and packaging.

Keep the application, FFmpeg and the voice model together when using a portable copy. Joining a voice channel enables the microphone by default. Click the microphone indicator or press **Ctrl + Shift + M** to mute. Closing the window keeps the call and screen sharing active in the tray. Use **Quit Manga** there to exit.

The [quick audio controls](docs/windows.md#quick-audio-controls) let you choose devices, set input and output gain, test a [voice profile](docs/windows.md#voice-profiles) and configure [push-to-talk](docs/windows.md#push-to-talk). The [network and contribution settings](docs/windows.md#personal-network-settings) control forwarding limits and local metrics. See also [connection checks](docs/windows.md#connection-check) and [notification sounds](docs/windows.md#notification-sounds).

## Desktop updates

On Windows, installed copies since 1.20.0 use the same verification key as 2.3.0. From 1.19.0 or earlier, close the guide and quit Manga in the tray. Run the [official installer](https://github.com/adrianosilveira13/dTalk-releases/releases/tag/v2.3.0) under the same Windows account. Keep your profile and server folders in place.

On [Linux](docs/linux.md), choose **Settings → Updates → Check and update**. With no call active, stay on the page to install and restart in one step. In a call you can download now and choose when to restart.

The [signed updater](docs/updates.md) checks GitHub on startup and every six hours when idle. Automatic updates install on quit. **Settings → Updates** keeps your existing preference. Portable copies on either system need manual installation.

Forks can [set up an independent channel](docs/updates.md#set-up-a-channel) or leave updates off. Protocol compatibility is independent of the publisher and signing key.

## Contribute

[Contribution guide](CONTRIBUTING.md) · [File an issue](https://github.com/adrianosilveira13/dTalk/issues) · [Report a vulnerability privately](SECURITY.md)

The dTalk protocol, original source code, Manga client and documentation are available under the [MIT License](LICENSE). See [third-party notices and artwork](NOTICE.md) for separate terms.

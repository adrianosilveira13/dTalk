# Implement a dTalk client

dTalk defines the bytes two peers exchange. Your client can use its own interface, storage, codebase and distribution channel. Start with a text-only room on loopback. Add audio, video and Internet connectivity as separate milestones.

## Choose an implementation path

| If you want to… | Start with… | First success |
| --- | --- | --- |
| Write a client in Rust | [Rust quickstart](../mesh/examples/quickstart.rs) and [engine API](../mesh/README.md) | Two synthetic devices exchange chat after the owner leaves. |
| Use another language | [Encoding rules](protocol/encoding.md), [transport](protocol/transports.md) and [Python implementation](../examples/python/wire.py) | Your encoder reproduces a signed object and your decoder rejects a changed byte. |
| Adapt an existing desktop app | [Manga for Windows](windows.md) and [UI](../src/ui) | Your build can join a new test room with its own disposable identity. |

The Rust engine lives in `mesh/`. The directory named `protocol/` holds the local `room-model` crate. The network specification is in [docs/protocol](protocol/README.md). Local commands, events and storage formats can differ between clients.

## Verify the format before connecting

1. Use the [public vectors](../mesh/tests/vectors.json) and the [fixture description](protocol/conformance.md). Compare bytes and signed payloads, including the non-ASCII example. Generate new keys for every real device.
2. Validate control messages against the [schema](protocol/schema.json). Also enforce size limits in bytes, permissions, counters and signature checks. A valid JSON document alone cannot grant access.
3. Implement the [isolated transport](protocol/transports.md) over loopback. Verify the peer identity against a test invitation before releasing the enrollment token. Preserve the exact protocol labels and domain strings in the draft.
4. Follow [admission](protocol/admission.md) and [session setup](protocol/sessions.md). Accept the signed grant, persist local credentials securely, send `hello` and wait for `welcome`. Keep a local identity separate for each server.
5. Exchange a [chat message](protocol/chat.md) and reconnect without reusing a spent invitation. Test a second peer, owner departure, invalid signatures and revoked membership before adding [media](protocol/media.md).

The [independent Python fixtures](../examples/python/README.md) exercise these steps against Rust. They deliberately limit their scope to isolated outgoing connections and synthetic media. A general-purpose client also needs durable state, bounds on incoming data, safe rendering and a way for peers to reach it.

## Target a new platform

Check the platform's networking model before choosing a profile. The isolated profile needs access to TCP sockets and the Internet profiles require the specified QUIC transport and discovery behavior. A browser environment that cannot provide the required sockets will need an adapter or a separately specified transport. Document any changes to trust or connectivity.

Choose a private keystore for identities, ask before accessing microphones or screens and handle cancellation during enrollment. Declare which profiles and features you support. Test each claimed capability against another implementation using the [compatibility checklist](protocol/conformance.md#compatibility-checklist).

## Distribute a fork

Choose a unique application identifier, executable name, settings directory, registry keys and installer shortcuts. Keep device identities separate from other installed clients. Provide your own release location and signing keys. Display the protocol draft you support independently of your application version.

If you fork Manga, review these places before running the fork on a computer that already has a client installed.

| Component | What to change |
| --- | --- |
| [Profile selection](../src/profile_path.rs) | Use your own directory. Remove the fallback that opens a previous Moxim or Fluxo profile. |
| [Installer](../installer/moxim.nsi) and [installation check](../src/platform/updates.rs) | Choose independent product names and paths. Remove the Moxim and Fluxo upgrade paths so your installer cannot replace an existing client. |
| [Windows resources](../assets/manga.rc), [window](../src/ui/shell.rs) and [icon](../assets/manga-source.png) | Update the product name, executable, icon and help viewer for your client. |
| [Update channel](updates.md#set-up-a-channel) | Leave checks disabled until you have an independent repository, product ID and verification key. |

Test both applications side by side with disposable profiles. Installing, upgrading and uninstalling your fork should leave the other application's files and Start menu entries intact.

Preserve the [license notices](../NOTICE.md). Share compatibility problems with a small synthetic example in the [issue tracker](https://github.com/adrianosilveira13/dTalk/issues). Use [private reporting](../SECURITY.md) for vulnerabilities.

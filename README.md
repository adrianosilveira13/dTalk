# dTalk

**dTalk is an open peer-to-peer protocol for small groups to talk, exchange messages and share a screen.** You can implement it in any language that supports the chosen transport and media formats. This repository includes a Rust library, a Windows reference client and a second implementation of the isolated profile in Python.

[Read the protocol](docs/protocol/README.md) · [Run a local demo](#run-a-local-demo) · [Build a client](docs/implementing-a-client.md) · [Windows releases](https://github.com/adrianosilveira13/dTalk-releases/releases)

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
| Fork the desktop application | [Windows client](docs/windows.md), [UI](src/ui), [media](src/media) and [Windows integration](src/platform) |
| Operate a relay or test connectivity | [Self-hosted relay](mesh/relay/README.md) and [network lab](tests/network-lab/README.md) |

The wire specification defines interoperability. A client can have its own branding, user interface, storage and distribution channel. The Python examples cover outgoing isolated sessions. Support for a device depends on the networking, cryptography and codecs available on that platform.

## Build the Windows client

The reference app targets Windows 11 x64. Its current executable is named `Fluxo.exe` and its interface and bundled user guide are in Brazilian Portuguese. **dTalk** is the name of the protocol. The library and Python examples run independently of this application.

With Rust, the Windows SDK and Visual Studio C++ build tools, use a developer PowerShell at the repository root.

```powershell
cargo build --locked --release --bin fluxo
```

See the [Windows build and usage guide](docs/windows.md) for FFmpeg requirements, cross-compilation, testing and packaging.

## Windows updates

The reference client supports [opt-in, signed updates](docs/updates.md). An installed build with a configured verification key can check GitHub, download a newer version in the background and install it on exit. Source builds without a key and portable copies skip update checks. The [release repository](https://github.com/adrianosilveira13/dTalk-releases) is reserved for distribution. Publishing source here does not ship an installer.

Forks can [set up an independent channel](docs/updates.md#set-up-a-channel) or leave updates off. All dTalk clients can interoperate without sharing a publisher or a signing key.

## Contribute

[Contribution guide](CONTRIBUTING.md) · [File an issue](https://github.com/adrianosilveira13/dTalk/issues) · [Report a vulnerability privately](SECURITY.md)

The dTalk protocol, original source code, Windows reference client and documentation are available under the [MIT License](LICENSE). See [third-party notices and artwork](NOTICE.md) for separate terms.

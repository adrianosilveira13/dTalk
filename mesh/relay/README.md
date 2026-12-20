# Private relay for peer rooms

This optional Rust executable provides a single authenticated Iroh relay and UDP address discovery. A room starts in the client. The relay has no room directory, user account database or administrative key for a room. It can see client network addresses, endpoint identifiers, timing and traffic volume. Anyone with its network credential can consume relay resources, including with a different compatible client.

The desktop's Internet modes work with the public relay map by default. Use this program if your group wants to operate its own infrastructure. It is experimental and intended for a small trusted group. Only run it on a host you control.

## Build or unpack

Use the operator archive for Windows x64 or Linux x86-64, or build from the repository or SDK root with Rust 1.100.1.

```sh
cargo build --locked --release --manifest-path mesh/relay/Cargo.toml
cargo test --locked --manifest-path mesh/relay/Cargo.toml
```

The native build lands under `mesh/relay/target/release` unless you specify another target directory. The integration test briefly starts a relay on loopback with an ephemeral HTTPS port and UDP port 7842. It rotates credentials, rejects the old token and an excess endpoint, then keeps a two-guest call alive over the relay after the owner exits. The test uses synthetic audio. Avoid concurrent tests on the same address and UDP port.

For release verification on the same platform, set the optional `ROOM_RELAY_TEST_EXE` environment variable to the absolute path of a trusted unpacked program before running the integration test. It will run that file for initialization, token rotation and service startup. Leave the variable unset to test the normal Cargo build.

The following examples assume the executable is in the current directory. On Windows use `.\room-relay.exe` in place of `./room-relay`. On Linux use `chmod u+x ./room-relay` if your ZIP extractor does not preserve permissions.

## Try it on one machine

Start in a private, non-synchronized directory. Choose a **new** directory name for each identity. On Linux run as an ordinary user. On Windows use a folder accessible only to the operator.

```sh
./room-relay init trial-state 127.0.0.1 8443
./room-relay check trial-state
./room-relay serve trial-state 127.0.0.1 80 16
```

The first argument after `serve` names the state directory. The second is the local IP to bind. In this example, all listeners use loopback. The other arguments set an 80 Mbit/s ingress limit per relay connection and 16 concurrent authenticated connections. The program stays in the foreground. Use Ctrl+C to stop it. On Linux it also handles SIGTERM.

In Manga open **Início → Relay próprio**, paste the contents of `trial-state/network.txt` and choose **Conferir rede**. Compare the entire network ID with the operator's output over a trusted channel. Save, select **Criar servidor → Opções avançadas**, keep **Híbrido**, select the private relay and enable **Só relay** to exercise it. Use separate disposable Windows profiles for multiple local clients. Share neither live credentials nor saved account directories in test reports.

## Run for a group

Choose a stable DNS hostname or public IPv4 address reachable from the group. For IPv6, use a hostname with an AAAA record during `init` and supply the local IPv6 bind address to `serve`. Iroh Relay 1.7 cannot use a bracketed IPv6 URL as the TLS server name. A residential address behind carrier NAT usually needs a different reachable host. A DNS name must resolve to the machine or to its forwarding gateway. Use a hostname without a scheme, port, path or final dot in `init`. In this example replace `relay.example.org` with that name and bind on an appropriate local address.

```sh
./room-relay init group-state relay.example.org 8443
./room-relay check group-state
./room-relay serve group-state 0.0.0.0 12 32
```

`0.0.0.0` listens on **all local IPv4 interfaces**. Use the specific local interface IP when possible. Allow the group's clients to reach TCP 8443 for HTTPS and UDP 7842 for address discovery. The discovery port is fixed in this version. If you choose another TCP port at initialization, keep the advertised and forwarded port the same. The auxiliary HTTP listener remains on loopback. The program makes no firewall, port-forwarding or DNS changes. Keep TLS end to end with this process. Web proxies that terminate TLS with another certificate will break the provisioned trust relationship.

- Keep `operator.json` private. It contains the TLS private key. Back it up in encrypted storage controlled by the operator. Losing that key requires new trust material.
- Deliver `network.txt` privately to each authorized participant. It contains a TLS trust anchor, origin and **shared bearer token**. Never publish the file, paste it into a ticket, include it in a process argument or send it to a public channel. Each device must explicitly authorize the network. The network code alone does not grant room access.
- Give the full network ID separately over an authenticated channel. Verify the host and ID before accepting a credential. Room invitations travel separately from relay credentials.
- The operator prints aggregate live, accepted and denied connection counts every minute. It does not intentionally log client addresses or messages. The host, routing provider and operating system may maintain separate logs.
- Set a budget with your hosting provider. The default rate is 12 Mbit/s of inbound relay data per connection with up to 32 admitted connections. Supported values are 1–1,000 Mbit/s and 1–512 connections. The limits permit bursts. They exclude discovery traffic, failed handshakes and transport overhead, and provide no monthly billing ceiling or denial-of-service protection. UDP address discovery is separate from authenticated relay admission.
- A direct path reduces relay load. Forced relay use, HD video and simultaneous viewers can cost significant bandwidth. Do not run load tests against public infrastructure.

## Replace access

Stop the process before rotating the token. This disconnects relay-only paths. Established direct paths can survive. Other users will need a fresh network code.

```sh
./room-relay rotate group-state
./room-relay check group-state
./room-relay serve group-state 0.0.0.0 12 32
```

Send the **new** `network.txt` to the remaining users. They reimport it in **Relay próprio** using **Atualizar código** and reopen their rooms. The URL, certificate, network ID and room keys stay unchanged. The old bearer is refused by the restarted process. The relay uses one shared token. Room access control remains independent. Block an unwanted device in the room as well.

A changed certificate or origin creates a different network. Do not silently replace the network of a saved room. For an unrecoverable operator key, provision a new network and create a new room or use an independently reviewed migration procedure.

## Synthetic load tests

For a controlled local test, create a private relay at `127.0.0.1` with at least 100 Mbit/s per connection and 16 slots. From the SDK or repository root use a synthetic 1080p60 FLV like the one generated in the network laboratory. Supply the private loopback code through standard input. The following example uses Bash.

```sh
cargo run --locked --release -p peer-rooms --features custom-relays --example soak -- \
  --members=6 --hybrid --force-loopback-relay network-test.flv 36 < trial-state/network.txt
```

Use `--loopback-relay` to require initial direct links and permit later migration to your local relay. Add `--cycle-viewer` before that flag to stress key changes. Test credentials must advertise the literal IPv4 loopback address. `relay_peak` counts observed directed link ends and `relay_checks` counts checks in which any relay path was observed. Observations are sampled, so short transitions can be missed.

The reference operator is distributed under the MIT license. Third-party components retain their respective licenses.

# dTalk reference client in Python

These examples implement the isolated outbound profile of draft 2 for text, voice and direct video. The transport and application messages are implemented in Python using [noiseprotocol](https://pypi.org/project/noiseprotocol/) and [cryptography](https://cryptography.io/en/latest/). It does not import the Rust client or use a native protocol binding.

Use a Python 3.11+ virtual environment. From the repository root, build the Rust fixture and run these commands inside the environment.

```sh
python -m pip install -r examples/python/requirements.txt
cargo build --locked -p peer-rooms --example echo --example media_echo --example handover --example hub
python examples/python/interop.py
python examples/python/media.py
python examples/python/handover.py
python examples/python/hub.py
python examples/python/vectors.py
```

The first script starts a one-minute server on 127.0.0.1, reads its single-use code from a private pipe and verifies the signed offer and the owner's handshake. The server has two channels. The Python client accepts a catalog with just the one permitted description, signs a message and verifies the response. Then it reconnects with a higher signed counter and **without** sending the bearer again. It retrieves the same signed response through history reconciliation. A final signed acknowledgement completes the test.

The second script uses another loopback server. Python signs and encrypts a real 720p H.264 keyframe and sends it with a synthetic Opus voice block. Rust validates the picture and decodes the tone. The server issues `cut`, starts a new stream, re-encodes the PCM and returns a newly protected keyframe. Python authenticates and decrypts it, checks the exact FLV bytes, and inspects the Opus frame header and size. It never opens an audio device or invokes a decoder. The guest mutes after accepting the second plan and stops watching after verification. These two signals synchronize this fixture only. No extra wire messages are needed.

The third script creates a **three-device network**. A Rust owner grants scoped access to a second Rust device and the Python client. Python requests nearby contacts with `find`, verifies the owner's signature on the other guest's permit and that guest's signature on its address, then authenticates it through Noise XX. It confirms that the owner socket has actually closed before the guests exchange signed text. Finally, it drops the remaining connection and redials the cached guest, still without the owner. The response must replay with its original signature.

`hub.py` exchanges synthetic files over an isolated link. It verifies the signed catalog and piece proofs in reverse order, sends a two-block file to Rust, waits for the new automatic seed and withdraws its listing. It also negotiates `dThub002`, verifies a signed multi-file index and downloads only the selected member.

The default executables are Cargo's debug examples named `echo`, `media_echo`, `handover` and `hub`, with `.exe` on Windows. If Cargo uses a custom target directory, pass `--server` and the path to the compiled fixture. This program launches that binary. Use only your own trusted build.

The client is intentionally limited to the bundled fixtures. It reserves a private loopback port while dialing out, does not accept incoming links and keeps no durable identity. It does not accept invitations from users or render untrusted messages. Use [the full specification](../../docs/protocol/README.md) for production validation, peer discovery, ongoing playback and forwarding.

The fourth script independently reproduces [the public conformance file](../../mesh/tests/vectors.json) and compares it byte for byte. Its fixed test seeds are public. Never copy them into an application. Only maintainers making an intentional change to the wire fixtures should pass `--write` to replace the committed data.

The draft 2 scripts were exercised with CPython 3.14.6 on Linux, noiseprotocol 0.3.1 and cryptography 51.0.1. They connected to both native Linux fixtures and Windows x64 fixtures under Wine. Python is only required to run these examples.

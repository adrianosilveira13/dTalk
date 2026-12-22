# Contributing to dTalk

A useful first change can be a failing interoperability case, a clearer description of a wire field or a fix for one of the clients. Use English for project documentation, code comments, pull requests and commit messages. Keep localized UI strings in the language of the surrounding interface.

## Local checks

Start with the toolchain in the [README](README.md). Run the checks that exercise your change.

```sh
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
python3 scripts/protocol_schema.py
```

For changes to the wire format, validate the schema and the independent client in a Python 3.11+ virtual environment.

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install -r examples/python/requirements.txt "jsonschema>=4,<5"
python scripts/test_protocol_schema.py
python examples/python/vectors.py
cargo build --locked -p peer-rooms --example echo --example media_echo --example handover --example hub
python examples/python/interop.py
python examples/python/media.py
python examples/python/handover.py
python examples/python/hub.py
```

On Windows, activate the virtual environment with `.\.venv\Scripts\Activate.ps1`. For changes to the desktop, follow the [Windows test instructions](docs/windows.md). For updater changes, [run the local signing and handoff tests](docs/updates.md#test-without-publishing) with disposable keys. The relay operator and network lab have their own Cargo manifests and test requirements.

## Protocol changes

1. Describe the observable behavior and identify the affected profile and draft.
2. Explain how an older client behaves. Include malformed input and permission checks when applicable.
3. Update the [specification](docs/protocol/README.md), schema generator, Rust implementation and independent fixtures together when they change.
4. Regenerate vectors only for a reviewed, intentional change. Use synthetic identities and compare the new bytes in both languages.

A wording change or a new product name should leave all signed byte strings and compatibility fixtures intact.

## Pull requests

Use a focused branch from `main`. Include a short description, reproduction steps and the checks you ran. Mention any skipped platform or network tests. When reporting a bug, use dummy identities and a fresh room. Keep credentials, private chat, recordings and identifying network information out of issues, logs and screenshots. Follow the [security policy](SECURITY.md) for sensitive reports.

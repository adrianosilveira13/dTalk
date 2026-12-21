#!/usr/bin/env bash
# Build a native desktop binary and a self-contained folder of Manga's own files.
set -euo pipefail
cd "$(dirname "$0")/.."
if ! command -v cargo >/dev/null && [[ -x "$HOME/.cargo/bin/cargo" ]]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
# The compiler can embed both the physical and logical home directory in
# diagnostic strings on immutable distributions such as Bazzite.
for prefix in "$HOME" "$(realpath "$HOME")"; do
    if [[ "$prefix" != / && "$prefix" != *' '* ]]; then
        export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="${CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS:-} --remap-path-prefix=$prefix=/build"
        export CFLAGS_x86_64_unknown_linux_gnu="${CFLAGS_x86_64_unknown_linux_gnu:-} -ffile-prefix-map=$prefix=/build"
    fi
done
# The offline license collector also inspects test dependencies.
cargo fetch --locked --target x86_64-unknown-linux-gnu
if [[ "${1:-}" == --chat-preview ]]; then
    shift
    cargo build --locked --profile chat-preview --bin moxim
    python3 scripts/voice_model.py
    python3 scripts/package_chat_preview.py "$CARGO_TARGET_DIR/chat-preview/moxim" "$@"
    exit 0
fi
cargo build --locked --release --bin moxim
python3 scripts/voice_model.py
python3 scripts/package_linux.py "$CARGO_TARGET_DIR/release/moxim" "$@"

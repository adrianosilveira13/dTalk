#!/bin/bash
# Native Apple Silicon desktop, including the model and standalone video helper.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -sm)" == "Darwin arm64" ]] || { echo "Requires macOS on Apple Silicon" >&2; exit 1; }
export MACOSX_DEPLOYMENT_TARGET=14.0
export CARGO_TARGET_DIR="$PWD/target"
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-1.98.0}"
# Keep the build user's home directory out of Rust and C diagnostics.
for prefix in "$HOME" "$(realpath "$HOME")"; do
    if [[ "$prefix" != / && "$prefix" != *' '* ]]; then
        export CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS="${CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS:-} --remap-path-prefix=$prefix=/build"
        export CFLAGS_aarch64_apple_darwin="${CFLAGS_aarch64_apple_darwin:-} -ffile-prefix-map=$prefix=/build"
    fi
done
cargo fetch --locked --target aarch64-apple-darwin
cargo build --release --locked --bin moxim
python3 scripts/voice_model.py
if [[ ! -x target/ffmpeg-9.1/ffmpeg || scripts/ffmpeg_macos.sh -nt target/ffmpeg-9.1/ffmpeg ]]; then
    bash scripts/ffmpeg_macos.sh
fi
python3 scripts/package_macos.py

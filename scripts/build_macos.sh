#!/bin/bash
# Native Apple Silicon desktop, including the model and standalone video helper.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -sm)" == "Darwin arm64" ]] || { echo "Requires macOS on Apple Silicon" >&2; exit 1; }
export MACOSX_DEPLOYMENT_TARGET=14.0
export CARGO_TARGET_DIR="$PWD/target"
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-1.98.0}"
cargo fetch --locked --target aarch64-apple-darwin
cargo build --release --locked --bin moxim
python3 scripts/voice_model.py
if [[ ! -x target/ffmpeg-9.1/ffmpeg || scripts/ffmpeg_macos.sh -nt target/ffmpeg-9.1/ffmpeg ]]; then
    bash scripts/ffmpeg_macos.sh
fi
python3 scripts/package_macos.py

#!/usr/bin/env bash
# Cross-compile on Linux or WSL without accessing a Windows user profile.
set -euo pipefail
cd "$(dirname "$0")/.."
target=x86_64-pc-windows-gnu
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --locked --workspace --target "$target" --all-targets -- -D warnings
# Keep the developer’s home directory out of binary diagnostics.
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS:-} --remap-path-prefix=$HOME=/build"
export CFLAGS_x86_64_pc_windows_gnu="${CFLAGS_x86_64_pc_windows_gnu:-} -ffile-prefix-map=$HOME=/build"
cargo build --locked --release --target "$target"

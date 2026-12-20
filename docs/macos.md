# Manga on macOS

This experimental desktop client targets macOS 14 or later on Apple Silicon. It uses Core Audio for voice, ScreenCaptureKit for screen selection, VideoToolbox for H.264 encoding and Keychain for the local profile key. See the [Portuguese user guide](pt-BR/macos.txt) for installation and permission prompts.

## Build the app and disk image

Use an Apple Silicon Mac with Xcode Command Line Tools, Python 3.11 or later, and Rust installed through rustup. Run these commands from the repository root.

```sh
rustup toolchain install 1.98.0 --profile minimal
bash scripts/build_macos.sh
open dist/Manga.app
```

The script checks the pinned FFmpeg source archive and voice model before packaging. The first build needs an internet connection. The app bundle includes both helpers and the notices in Contents/Resources. The DMG and its SHA-256 checksum are in `dist/`. The DMG includes an Applications shortcut for drag-and-drop installation.

The default signature is ad hoc for local testing. Public distribution requires a separate Developer ID signing and notarization process. The app does not use the Windows or Linux update channel. Install new builds manually and keep the profile in `~/Library/Application Support/Manga`.

## Test

```sh
export RUSTUP_TOOLCHAIN=1.98.0
cargo test --locked --workspace --lib --bin moxim
cargo build --locked --bin moxim
python3 scripts/test_desktop.py --lang pt-BR --suite navigation
python3 scripts/test_desktop.py --lang pt-BR --suite appearance
cargo test --locked --lib core_audio::silent_playback -- --ignored
PATH="$PWD/target/ffmpeg-9.1:$PATH" cargo test --locked --lib media::session::adaptive_test -- --ignored --test-threads=1
```

The desktop tests use a temporary profile. The video tests send synthetic frames between isolated peers. The silent playback test needs a default audio output.

Before distributing a build, check microphone consent, device changes, Keychain access after an upgrade, selection and revocation of individual windows and displays, system audio with the call excluded, shortcuts and a call with another computer. Push-to-talk requires focus. Window sharing sends video only. System audio is opt-in for display sharing.

# Manga on macOS

[Download the current Mac release, 2.3.0](https://github.com/adrianosilveira13/dTalk-releases/releases/tag/v2.3.0). The 2.4.0 features below are available to test in a local build. Public 2.4.0 packages cover Windows and Linux.

This experimental desktop client targets macOS 14 or later on Apple Silicon. It uses Core Audio for voice, ScreenCaptureKit for screen selection, VideoToolbox for H.264 encoding and Keychain for the local profile key. See the [Portuguese user guide](pt-BR/macos.txt) for installation and permission prompts.

In Manga 2.4, open **File hub → New publication** to share files or folders. For a private conversation, use **+ → Send files** or drop a folder. For a one-to-one chat the contact needs to be online with Manga 2.4 or later. In a private group running 2.4, the card can wait for each recipient. Downloading a file still requires a participant with the requested data. Select individual files and choose a destination in Finder. Transfers have no application size cap per file. Downloads supply verified parts and seed automatically on completion. Use **My uploads → Stop sharing** to keep a file without sending it. [Transfer controls](windows.md#file-hub)

When adding a sound, drag the handles on the waveform or type the start and end times. Preview the selection privately before saving up to a minute to the server.

In chat, use ⌘K to open private conversations and ⌘F to search. ⌘⇧F opens server search, with private history excluded by default. Type `/` to browse 24 commands. Scroll, use the arrow keys and press Tab to choose. Use ⌘E for the text emoji picker with categories, localized names and skin tone choices. Use ⌘⇧L to see participants, shared files and links. Use ⌘S to manage text drafts. ⌘⇧R opens personal reminders for the current server. Snooze for an hour or complete the reminder and keep the bookmark. Due reminders remain visible after reopening the server. Use ⌘[ and ⌘] to navigate back and forward within the current server. The regular client stores up to 1,000 messages per private conversation on participant devices. Clear your copy from the conversation menu. See the [local storage guide](local-privacy.md). Check chat shortcuts, attachments and offline history in a disposable profile when testing a new build.

The optional desktop alerts setting adds an unread dot to the menu bar icon and requests attention in the Dock for new private messages and highlighted channel mentions or replies while Manga is in the background. No message text is posted to Notification Center.

## Build the app and disk image

Use an Apple Silicon Mac with Xcode Command Line Tools, Python 3.11 or later, and Rust installed through rustup. Run these commands from the repository root.

```sh
rustup toolchain install 1.98.0 --profile minimal --component rust-docs
bash scripts/build_macos.sh
open dist/Manga.app
```

The script checks the pinned FFmpeg source archive and voice model before packaging. The first build needs an internet connection. The app bundle includes both helpers and the notices in Contents/Resources. The DMG and its SHA-256 checksum are in `dist/`. The DMG includes an Applications shortcut for drag-and-drop installation.

The experimental build uses an ad hoc signature and has no Apple notarization. macOS may block the app or ask for Keychain access. Install the published 2.3.0 build from its DMG or [update from 2.1.0 or later](updates.md) using **Manga → Check for updates**. The updater verifies the signed `macos-arm64.json` index and replaces the app in a writable Applications folder. The profile stays in `~/Library/Application Support/Manga`.

## Try chat without installing

After setting up the Apple Silicon toolchain, run these commands from the source tree. The launcher starts a local room with a synthetic microphone, Nina and Caio. Use **Demonstração local → Reabrir offline** to try reopening and clearing a conversation with both peers offline. Close the window to discard the test profile.

```sh
export RUSTUP_TOOLCHAIN=1.98.0
export MACOSX_DEPLOYMENT_TARGET=14.0
cargo build --locked --bin moxim
PATH="$PWD/target/ffmpeg-9.1:$PATH" python3 scripts/package_chat_preview.py --run target/debug/moxim
```

Video playback needs FFmpeg on PATH. The rest of the chat works without it. Use the development launcher only in a test session.

## Test

```sh
export RUSTUP_TOOLCHAIN=1.98.0
cargo test --locked --workspace --lib --bin moxim
cargo build --locked --bin moxim
python3 scripts/test_desktop.py --lang pt-BR --suite navigation
python3 scripts/test_desktop.py --lang pt-BR --suite appearance
python3 scripts/test_desktop.py --lang pt-BR --suite chat
python3 scripts/test_desktop.py --lang pt-BR --suite dock
cargo test --locked --lib core_audio::silent_playback -- --ignored
PATH="$PWD/target/ffmpeg-9.1:$PATH" cargo test --locked --lib media::session::adaptive_test -- --ignored --test-threads=1
```

The desktop tests use a temporary profile. The dock test minimizes a three-person loopback call with each title bar button and restores the window through AppKit. It checks that the call stays connected and the tabs still respond after each restore. Set `MOXIM_QA_MINIMIZED=160` for a run lasting over five minutes. The video tests send synthetic frames between isolated peers. The silent playback test needs a default audio output.

Before distributing a build, check microphone consent, device changes, Keychain access after an upgrade, selection and revocation of individual windows and displays, system audio with the call excluded, shortcuts and a call with another computer. Push-to-talk requires focus. Window sharing sends video only. System audio is opt-in for display sharing.

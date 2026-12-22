# Manga for Linux

This experimental native client targets x86-64 Bazzite 44 with KDE Plasma, Wayland and PipeWire. It uses the same dTalk protocol, Rust network engine and Brazilian Portuguese interface as the Windows client. See the [desktop guide in Portuguese](pt-BR/linux.md) for the controls.

## Build and run

Use a current stable Rust toolchain with Cargo, a C compiler, the PulseAudio client libraries, and Python 3.11 or newer. The release package includes the Rust standard library notices. If you installed a minimal toolchain with rustup, add them with `rustup component add rust-docs`.

From the repository root, run these commands for a development build with the full voice filter.

```sh
cargo build --locked --bin moxim
python3 scripts/voice_model.py --beside target/debug/moxim
./target/debug/moxim
```

For a release, run the packaging script. The first build downloads Cargo dependencies and the pinned DeepFilterNet3 model. The script checks the model digest before packaging.

```sh
./scripts/build_linux.sh
cd dist
sha256sum --check Manga-Linux-2.4.0-x86_64.tar.gz.sha256
./Manga-Linux-2.4.0-x86_64/Manga
```

To move the application, extract the entire `.tar.gz` on a compatible machine. Keep `dfn3_ll.nnef.tar`, the guides and the license notices beside `Manga`. The archive omits profiles, credentials and system codecs. A portable copy requires manual updates. Quit it before replacing the release folder.

## File hub and private transfers in 2.4

In **File hub → New publication**, select files and folders, describe the contents and review their relative paths. In a private chat use **+ → Send files** or drop a folder. Only the participants can exchange it. For a one-to-one chat the contact needs to be online with Manga 2.4 or later. In a private group running 2.4, the card can wait for each recipient. Downloading a file still requires a participant with the requested data. Neither route imposes a size limit per file. Pick the files you need and review the space left on the target filesystem. Verified downloads seed automatically. In **My uploads**, use **Stop sharing** to keep a file without sending it. [Transfer controls](windows.md#file-hub)

## Evaluating the chat

Use the [text chat controls](windows.md#text-chats) for channels, private pairs and groups. The regular portable binary uses your normal Linux profile. For a fresh temporary profile, a synthetic microphone and two simulated peers, build the preview from the repository root with the compiler, binutils and packaging dependencies installed.

```sh
bash scripts/build_linux.sh --chat-preview
./dist/avaliacao-2.4.0/Previa-Manga-Linux-2.4.0/Experimentar-Manga
```

The `chat-preview` profile optimizes the client and enables the desktop test controls. Ordinary releases omit these controls. You can also use `python3 scripts/package_chat_preview.py --run target/debug/moxim` after a debug build to run the preview without packaging it.

Keep the resources folder next to the launcher. In **Demonstração local**, use **Reabrir offline** to restart with the same temporary profile and no simulated peers online. Closing the window with X discards the preview profile. Use sample files. External saves and clipboard contents can remain after closing. The interactive preview requires a graphical session. Video attachment playback uses FFmpeg from the system. To check chat automatically on an isolated desktop, run `python3 scripts/test_desktop.py --suite chat --lang pt-BR` with the debug binary.

Desktop alerts are opt-in under **Settings → Chat**. They add an unread dot to the application and tray icons. In the background Manga can request a transient, silent notification via the session bus for private messages and highlighted channel mentions or replies. The service receives generic text only. A supported default action restores the window. Desktop settings determine presentation, history and attention requests. The preview suppresses system notifications.

## Upgrading and using Manga 2

**From 2.0.0 or earlier**, choose **Quit Manga** in the tray. Extract the official release and run `bash instalar.sh` in the extracted directory once, as your regular user. Start Manga from the applications menu. Use the same login and unlock the same Secret Service keyring to migrate existing profiles and memberships. Draft 2 contacts and invitations from 2.0.0 continue to work. Groups upgrading from 1.x need Draft 2 clients and new `P2P2-` invitations.

**Starting with 2.0.1**, open **Settings → Updates**. Use **Check and update** and stay on the page to verify, install and restart. Leaving the page or starting a call cancels the immediate restart. During a call or a screen share use **Check and download**. Choose when to restart or install on quit. Closing to the tray keeps the call running.

Automatic checks run when idle at startup and every six hours. You can disable them on the same page. GitHub receives the network address and requested files. Room data stays out of these requests. Manga keeps the previous version directory when it switches the menu to a [verified update](updates.md). After a failed install, reopen the current version from the menu and retry.

Servers are at the top. **Channels** and **Members** are tabs on the left. Room chat stays on the right. Press **F1** to replay the six-step introduction. Appearance settings include eight full palettes and reduced motion. The app icon follows the palette. Open the Soundboard from the waveform in the call or the shortcut beside Share screen. Owners can choose Edit server from the active server menu, crop a photo or choose an icon, then save to share it with members. You can switch languages during a call. The archive includes `docs/quickstart.txt` in all six languages.

Use **Privacy** to compare device codes and choose your route. A direct connection attempt can reveal your IP to peers even if traffic ultimately goes through the relay. **Relay only** keeps direct paths disabled even during a relay outage. To move memberships to another computer, first [create an encrypted recovery file](local-privacy.md) while you can still unlock the old account. Keep the password separately. Restore to an empty profile and use the recovered device identity on one computer at a time.

## Desktop services

For an optional per-user installation, run `bash instalar.sh` inside the extracted folder without sudo. It copies the application to a versioned folder in `~/.local/opt` and adds Manga to the XDG applications menu. Keep the launcher pointing at this installation to receive signed updates. Older folders and profiles stay in place.

| Feature | Requirements and behavior |
| --- | --- |
| Interface | A graphical session with OpenGL. The release enables Wayland and X11. Plasma provides the tray and desktop notifications for permission requests. |
| Profiles | A session bus and an unlocked Secret Service, such as KWallet with Secret Service enabled. The key stays in the desktop vault. Copying the profile directory alone will not transfer access. |
| Calls | PipeWire with its PulseAudio server or PulseAudio, `libpulse`, `libpulse-simple` and `pactl`. A monitor of an output device is excluded from microphone choices. |
| Sharing | The desktop ScreenCast portal, PipeWire, `gst-launch-1.0` with `pipewiresrc`, `videoconvertscale`, `videorate` and `fdsink`, and FFmpeg with H.264 decoding and `libx264` encoding. Automatic encoding uses the CPU. Hardware options require compatible drivers and encoders. |
| Shortcuts | Push-to-talk works while Manga has focus. Global game shortcuts require permission from the GlobalShortcuts portal. |
| Files | The desktop FileChooser portal opens the system picker. The local guides and folders open with `xdg-open`. |

The profile root defaults to `~/.local/share/Manga` and respects `XDG_DATA_HOME`. Unlock the same desktop vault when reopening a profile.

The window picker lists titles where KDE's window runner or the X11 window manager exposes them. Selecting a title opens the system picker. The portal determines which window is authorized. On restricted desktops, use **Escolher janela** directly. Each authorized source gets its own card and a local preview where available. Only the confirmed card goes live when you click **Transmitir**. Close or replace a source to discard its authorization. Cursor changes require another selection.

Window sharing carries video only. For an entire screen, **Som do PC** uses per-application PulseAudio monitor streams on the default output. It excludes Manga's own playback, including voice, effects and private previews. Other applications and their notifications can still be audible.

## Verify a build

Run the [workspace checks](../CONTRIBUTING.md#local-checks) first. Inspect the local media tools if screen sharing fails.

```sh
pactl info
for plugin in pipewiresrc videoconvertscale videorate fdsink; do
    gst-inspect-1.0 "$plugin" >/dev/null || exit 1
done
ffmpeg -hide_banner -encoders | grep libx264
cargo test --locked --lib synthetic_frame_reaches_ffmpeg -- --ignored
```

For the version 2 desktop checks, build the debug client and use a graphical session with working audio. The Python runner creates temporary profiles, starts only loopback peers, checks UI state and removes the fixtures on exit. Use `--suite navigation`, `--suite trust` or `--suite appearance` to run just one group. The latency test measures synthetic input through the decoder and receive buffer on a local call. Hardware and Internet delay are outside this measure.

```sh
cargo build --locked --bin moxim
python3 scripts/test_desktop.py --lang en
cargo test --locked -p moxim --lib media::audio::call_test::measure_input_to_mixer -- --ignored --exact --nocapture
```

To keep images of a navigation, local chat and voice session with disposable peers, run the debug client separately.

```sh
test_root=$(mktemp -d)
XDG_DATA_HOME="$test_root" ./target/debug/moxim --qa --test=p2p-nav
test -s "$test_root/MoximStudio-QA/navigation.jsonl"
test ! -e "$test_root/MoximStudio-QA/qa-timeout"
```

The debug harness stores its screenshots and synthetic profile under the temporary root. The release build disables this harness. Test hardware input, the desktop permission dialog and device switching separately on the target machine.

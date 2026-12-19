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
sha256sum --check Manga-Linux-1.20.0-x86_64.tar.gz.sha256
./Manga-Linux-1.20.0-x86_64/Manga
```

To move the application, extract the entire `.tar.gz` on a compatible machine. Keep `dfn3_ll.nnef.tar`, the guides and the license notices beside `Manga`. The archive omits profiles, credentials and system codecs. Updates are manual. Quit Manga before replacing the release folder.

## Desktop services

For an optional per-user installation, run `bash instalar.sh` inside the extracted folder without sudo. It copies the application to a versioned folder in `~/.local/opt` and adds Manga to the XDG applications menu. Run it again from a later release to update the launcher. Older folders and profiles stay in place.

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

To exercise navigation, local chat and voice with disposable peers, run a debug build in a graphical session.

```sh
test_root=$(mktemp -d)
XDG_DATA_HOME="$test_root" ./target/debug/moxim --qa --test=p2p-nav
test -s "$test_root/MoximStudio-QA/navigation.jsonl"
test ! -e "$test_root/MoximStudio-QA/qa-timeout"
```

The debug harness stores its screenshots and synthetic profile under the temporary root. The release build disables this harness. Test hardware input, the desktop permission dialog and device switching separately on the target machine.

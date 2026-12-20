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
sha256sum --check Manga-Linux-2.0.0-x86_64.tar.gz.sha256
./Manga-Linux-2.0.0-x86_64/Manga
```

To move the application, extract the entire `.tar.gz` on a compatible machine. Keep `dfn3_ll.nnef.tar`, the guides and the license notices beside `Manga`. The archive omits profiles, credentials and system codecs. Updates are manual. Quit Manga before replacing the release folder.

## Upgrading and using Manga 2

Choose **Quit Manga** in the tray before updating. Run `bash instalar.sh` in the extracted directory to update the launcher. Use the same login and unlock the same Secret Service keyring to migrate existing profiles and memberships. All participants need a Draft 2 client. Owners create new `P2P2-` invitations and existing contacts exchange `P2PR2-` reconnection codes when needed.

Servers are at the top. **Channels** and **Members** are tabs on the left. Room chat stays on the right. Press **F1** to replay the six-step introduction. Appearance settings include eight palettes and reduced motion. You can switch languages during a call. The archive includes `docs/quickstart.txt` in all six languages.

Use **Privacy** to compare device codes and choose your route. A direct connection attempt can reveal your IP to peers even if traffic ultimately goes through the relay. **Relay only** keeps direct paths disabled even during a relay outage. To move memberships to another computer, first [create an encrypted recovery file](local-privacy.md) while you can still unlock the old account. Keep the password separately. Restore to an empty profile and use the recovered device identity on one computer at a time.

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

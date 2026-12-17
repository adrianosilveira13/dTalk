# Moxim for Windows

**Moxim** is the Windows 11 x64 reference client for dTalk Draft 1. It supports channels, voice, text chat, invitations and screen sharing. The name is a Brazilian Portuguese adaptation of the Japanese telephone greeting *moshi moshi*. This walkthrough explains the controls in English.

![Two saved servers on the Moxim home screen](pt-BR/guide/janela.png)

## Upgrading from Fluxo

Moxim 1.4.0 introduces the new name. Close the previous application and guide before installing. The installer recognizes a registered per-user Fluxo installation, replaces its program files in place and updates the Start menu entries to **Moxim** and **Guia do Moxim**. A separate portable copy stays untouched. An installation without the updater or its verification key needs a manual first upgrade.

Moxim opens existing profiles in place. Keep the original profile folder. The new name has no effect on the wire protocol, invitation format or device identity.

## Run two devices

1. Open the application and select **Criar servidor** (Create server) or the **+** icon. Pick a name and select **Criar e abrir** (Create and open).
2. For a private routed IPv4 network, select **Opções avançadas → Isolado** before creation. For Internet connectivity, review the [transport choices](protocol/transports.md). Hybrid is the default.
3. Use **Convidar** (Invite) to create a single-use code for the other device. Send it privately. Keep the owner connected for the first admission.
4. On the other device choose **Entrar com convite** (Join with invitation), paste the code, review the server and select **Entrar** (Join). A saved server can be opened from the sidebar later.
5. Open the same voice channel on both devices. The microphone starts muted. Choose **Transmitir tela → Vídeo de teste → Iniciar teste** to send synthetic video without capturing your screen.
6. Inspect **Painel P2P → Conexão → Ver rotas** to check the paths between devices. With three devices, confirm the guests have a route to each other before the owner exits.

One voice call can be active at a time. Switching calls ends your outgoing stream and starts the new call muted. The local guide opens with **F1**. You can inspect audio devices using `Moxim.exe --audio`.

## Settings

Moxim displays server initials in a narrow sidebar. Hover over a server to see its name, status and short ID. Right-click for server options. While browsing another server, the phone or broadcast icon returns you to the call. Select the top icon for **Início** (Home).

Open **Configurações** with the gear next to the headphones in a server, or select your avatar at the bottom of the Home sidebar. The settings panel groups profile, microphone, voice processing, audio output, broadcast, notification, shortcut and update controls. Press **Ctrl + F** and try `ruido`, `volume do jogo` or `60 fps`. Accents and case are optional. Use the arrow keys to move through results, **Enter** to select a section and **Esc** to clear the search or close the panel.

![The Moxim settings panel showing a sample profile, search and eight sections](pt-BR/guide/configuracoes.png)

Settings save automatically. Finish editing your name with **Enter** or by leaving the field. The text below the sidebar tells you which settings you are changing.

- At **Início**, set the default profile for new servers and the audio and video defaults for servers that follow them. An active call follows changes to the defaults it uses.
- Inside a server, edit the profile other members see and choose local devices, volumes and stream settings for that server. **Usar padrão do Moxim** resets the open media section to the application defaults. **Padrão do Windows** follows the system device.
- **Atalhos** and **Atualizações** apply across servers on this computer.

Switching microphone or output can briefly pause sound while Windows opens the device. The call stays connected and changing the input preserves mute. In **Transmissão**, changing the resolution, frame rate, encoder or cursor can briefly interrupt video while the encoder restarts. The source and voice session stay the same.

## Notification sounds

Open **Configurações → Sons e avisos**. The eight switches start on. Use the play button to audition an enabled sound on the selected output. **Volume dos avisos** starts at 50% and ranges from 0% to 100% independently of call, voice and game levels. Set defaults at Home or override this section in a server.

![Notification volume and eight sound switches in Moxim](pt-BR/guide/sons.png)

On entry, the joining participant hears a different sound from everyone already in the voice channel. Only the remaining participants hear a departure. Microphone changes play locally for the person speaking. Starting and ending a broadcast alert the entire call. Deafening suppresses call alerts. A new private message alerts only the recipient, including outside a call. Message history, edits, reactions and public chat are silent.

The Windows client decodes the eight embedded stereo MP3s once at 48 kHz. The local mixer adds them to the selected WASAPI output and its acoustic echo reference. The clips never enter the voice or game packet encoder. The client tracks confirmed channel membership and the broadcaster across repeated snapshots and quality changes. Explicit exits are immediate. A missing peer has six seconds to reconnect before a departure is announced.

## Quick audio controls

Use the arrows beside the microphone and headphones in the call controls or the profile bar. You can also right-click either icon. Clicking the icon itself still toggles the microphone or deafens the call. With push-to-talk enabled, the microphone button pauses or resumes the key.

**Microphone.** Choose **Dispositivo de entrada**, change **Perfil de entrada** or adjust **Volume de entrada**. **Nível de entrada** shows the outgoing microphone signal after voice processing and manual gain. The meter stays idle while muted. Opening the menu does not start a recording.

![Microphone menu with a device, input profile, volume slider and live level meter](pt-BR/guide/microfone.png)

**Headphones.** Choose **Dispositivo de saída** and adjust **Volume de saída**. This changes local playback while preserving the relative voice, game and participant levels. It leaves your outgoing microphone and shared game audio unchanged.

![Headphone menu with the output selector and volume slider](pt-BR/guide/fone.png)

Each level starts at **100%**, including on upgrade. Drag from **0% to 200%**, or click the slider and use the left and right arrows for one-point steps. Double-click the slider to reset it to 100%. At 0% the corresponding signal is silent, but the device stays active. Use the microphone button to stop capture. Start low and raise the level gradually to avoid distortion.

Select **Configurações de voz** to open the matching settings section. From **Início**, set the defaults. In a server, **Usar padrão do Moxim** restores the current section.

## Voice profiles

Under **Configurações → Perfil de voz**, choose the processing for your microphone. Changes take effect during the call.

- **Voz focada** (Focused voice) is the default. It combines echo cancellation, noise isolation and automatic digital gain.
- **Entrada direta** (Direct input) bypasses all three effects. Upgrades map a previous explicit choice to disable isolation to this profile, including per-server overrides.
- **Personalizado** (Custom) remembers individual switches. Changing a switch selects this profile. Selecting a preset keeps the last custom combination.

![Individual controls for noise isolation, echo cancellation and gain](pt-BR/guide/voz.png)

Each session uses [Sonora](../NOTICE.md) AEC3 with a short, bounded mono reference from the local Moxim output mix, after volume adjustments. Switching the output resets the reference. Other applications are outside the reference. AGC2 runs after noise isolation, with a digital gain ceiling of 18 dB and a peak limiter. Windows device gain stays unchanged. These settings apply to the outgoing microphone only.

## Push-to-talk

**Configurações → Atalhos → Apertar para falar** starts off. Choose F2, F3, F5, F6 (default), F7, F12, Mouse 4 or Mouse 5. Hold the selected key or button to speak and release it to mute. Choose a binding that does not conflict with your game. It works independently of the optional game shortcuts. The microphone button and **Ctrl + Shift + M** pause or resume the binding. Changing the binding or disabling the feature closes the microphone. Release the key before speaking again after a room change, input switch, private test or deafen.

During an active call, the media worker checks just the selected button independently of the window refresh rate. The button remains available to the foreground application. When the microphone closes, queued frames from the previous capture are discarded.

## Microphone noise isolation

Use the sliders button next to hang up and toggle **Isolamento de ruídos** in **Áudio da chamada**. To set the default for other servers, use **Início → Configurações → Microfone**. Choose **Usar padrão do Moxim** in the server's **Microfone** panel to restore the input device, input level and voice profile. Use that command under **Perfil de voz** to reset processing alone.

Mute the microphone and keep sound on. Click the arrow next to the microphone, select **Configurações de voz → Testar** and talk for up to eight seconds. Watch the input meter. Click **Concluir** to finish early, then **Ouvir** to listen. Toggle isolation as the same recording plays. The last choice takes effect immediately. The sample stays in memory on the local computer. **Descartar**, switching inputs or leaving the section clears it. Neither recording nor playback feeds the room.

The Windows client processes 480 mono samples at 48 kHz before Opus encoding. The noise stage keeps its input and bypass paths aligned by delaying them one 10 ms frame. RNNoise starts immediately while a background thread checks and prepares the bundled low-latency DeepFilterNet3 model. If the model is unavailable or too slow, RNNoise continues. The two paths fade between aligned samples. The game audio, incoming voices and dTalk wire format are unchanged. The filter can reduce fan, wind, keyboard and mouse noise. It does not identify the intended speaker. TV dialogue and other voices may still be audible. Use headphones to avoid echo.

## Build from source

The workspace uses Rust 2024. Install a current stable Rust toolchain with rustfmt and Clippy. The desktop needs FFmpeg for screen capture and playback. The protocol demo runs independently of FFmpeg.

### Windows

Open a Visual Studio developer PowerShell with the Windows SDK and C++ tools installed. Run these commands at the root of the checkout.

```powershell
rustup target add x86_64-pc-windows-msvc
./scripts/build.ps1
```

The expected binary is `target/x86_64-pc-windows-msvc/release/moxim.exe`. The GNU toolchain is the cross-build path tested for the initial public source tree. The MSVC path requires independent verification. For a local debug build on Windows, use `cargo build --locked`. Distributions use `Moxim.exe` and `GuiaMoxim.exe`.

### Linux or WSL

Install a host C toolchain, MinGW-w64 x86-64 GCC and windres. Then run the following.

```sh
rustup target add x86_64-pc-windows-gnu
bash scripts/build.sh
```

Copy `target/x86_64-pc-windows-gnu/release/moxim.exe` to a Windows directory. Place a compatible `ffmpeg.exe` alongside it. Moxim 1.9.0 uses FFmpeg 8.1.2 with `gfxcapture`, H.264, libx264, AMF, NVENC and QSV. Its [source bundle](https://github.com/adrianosilveira13/dTalk-releases/releases/download/v1.9.0/FFmpeg-8.1.2-source.zip) includes the build script and dependency sources. Only use binaries from sources you trust.

### Voice model

The development executable can run with the built-in RNNoise model alone. For the same filter as the installer, provide the path to the development executable after building it. This example uses the Windows GNU target.

```sh
python3 scripts/voice_model.py --beside target/x86_64-pc-windows-gnu/debug/moxim.exe
```

The helper downloads a [pinned archive](../NOTICE.md) on the first run. To work offline, supply a copy with `--archive /path/to/sew-dfn3-0.11.11.tar.gz`. It verifies the archive and the model using SHA-256, caches the archive under `target/voice` and places `dfn3_ll.nnef.tar` next to the executable. Keep this file intact when moving the client. Moxim never downloads models at runtime.

## Test

Run `cargo test --workspace --locked` for the default suite. On Windows, run the desktop checks in a test session with an interactive desktop. The profile test creates a disposable local profile. The navigation and call scripts need debug builds. Keep the test binary separate from your regular installation.

```powershell
./scripts/test-p2p-profile.ps1 -Executavel ./target/release/moxim.exe
./scripts/test-navigation.ps1 -Executavel ./target/debug/moxim.exe
./scripts/test-p2p.ps1 -Executavel ./target/debug/moxim.exe
```

Place `ffmpeg.exe` next to the debug executable. The navigation test uses synthetic microphone samples, test video and a disposable profile. It checks search and quick audio controls at 930 × 610, independent 0%, 100% and 200% levels, live media edits and persistence after reopening. The two opt-in `media::session::adaptive_test` checks also need FFmpeg beside the Windows library test executable. The opt-in library tests under `media::audio::` exercise the packaged model, live fallback, isolated Opus calls, silent output and process loopback. Place the model next to the Windows library test executable and run it with `--ignored media::audio:: --test-threads=1`. No physical microphone is opened by these tests.

The Windows library suite includes a two-peer push-to-talk test with synthetic microphone input. For a separate foreground game check on a disposable desktop, run the library test executable with `--ignored --nocapture media::session::talk_test::game_in_foreground`. Focus the game and follow the press and release prompts for F6. Run the speech gain test on a Windows system with the offline speech synthesizer installed. For a listening check, compare the three profiles on each available microphone, first with headphones and then with speakers. Ask the remote participant to alternate speaking and listening while you change your distance from the microphone.

To exercise a migration, pass `-VersaoAnterior` with a path to a previous build to the profile test. Additional opt-in tests can contact public infrastructure or exercise local audio devices. Read their requirements before running them.

## Package a Windows build

The packaging path below uses a clean Git checkout, Python 3.11+, NSIS 3, Rust with its documentation component, MinGW-w64 and an FFmpeg build with its matching `README.txt` and `LICENSE` alongside the `bin` directory. Install the Python dependency in a virtual environment. Run the Windows build first, then use the same checkout.

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install "markdown-it-py>=3,<4"
python scripts/voice_model.py
bash scripts/build_guide.sh
python scripts/package_client.py /path/to/ffmpeg/bin/ffmpeg.exe
python scripts/installer.py --test
```

The test installer uses separate registry entries and a test directory. Validate it on a disposable Windows account with `scripts/test-installer.ps1` before building a distribution installer. Running `python scripts/installer.py` locally creates the regular installer, portable library kit, source archive and checksums in `dist/`. The portable client archive is an input. To build just the library kit, first populate the Cargo cache and run `python scripts/sdk.py`.

Review [third-party notices](../NOTICE.md) before distributing any binaries. The source repository and the [distribution repository](https://github.com/adrianosilveira13/dTalk-releases) have separate purposes. Publishing a source commit does not publish an installer.

## Updates

Open **Início → Atualizações** (Home → Updates) to see whether the current installation supports signed updates. New installations with a configured key check GitHub automatically on startup. Turn off **Atualizações automáticas** to switch to manual checks. Upgrades preserve your previous choice. The portable build skips these checks.

After downloading, choose **Atualizar ao sair** to keep talking until normal exit. Starting with the 1.6.0 client, **Reiniciar e atualizar** ends the current call and broadcast, installs the update and reopens Moxim. Close the guide first. When upgrading from 1.5.0, the older client still requires leaving the call for an immediate restart.

Read [Windows updates](updates.md) for the update settings, offline tests, signing instructions and release procedure. Test builds use their own installation directory and a temporary key. A fork should choose its own application identifier and channel before distribution.

## Storage and privacy

Moxim stores a new profile in `%LOCALAPPDATA%\Moxim`. A recognized profile in `%LOCALAPPDATA%\Fluxo` remains in that location. If both contain profile data, Moxim uses the Moxim profile without merging them. Device secrets and protected history remain tied to the Windows user account. The uninstaller preserves profile data. Never attach it to an issue. Forgetting a server on the owner's only device can permanently remove administrative access.

Diagnostics are optional and local. The app can export JSON and CSV when requested. Review exports before sharing them. Refer to the [protocol security boundaries](protocol/conformance.md#security-boundaries) for transport and membership limits.

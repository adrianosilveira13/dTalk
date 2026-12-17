# Moxim for Windows

**Moxim** is the Windows 11 x64 reference client for dTalk Draft 1. It supports channels, voice, text chat, invitations and screen sharing. The name is a Brazilian Portuguese adaptation of the Japanese telephone greeting *moshi moshi*. This walkthrough explains the controls in English.

![Two saved servers on the Moxim home screen](pt-BR/guide/janela.png)

## Upgrading from Fluxo

Moxim 1.4.0 introduces the new name. Close the previous application and guide before installing. The installer recognizes a registered per-user Fluxo installation, replaces its program files in place and updates the Start menu entries to **Moxim** and **Guia do Moxim**. A separate portable copy stays untouched. An installation without the updater or its verification key needs a manual first upgrade.

Moxim opens existing profiles in place. Keep the original profile folder. The new name has no effect on the wire protocol, invitation format or device identity.

## Run two devices

1. Open the application and select **Criar servidor** (Create server). Pick a name and select **Criar e abrir** (Create and open).
2. For a private routed IPv4 network, select **Opções avançadas → Isolado** before creation. For Internet connectivity, review the [transport choices](protocol/transports.md). Hybrid is the default.
3. Use **Convidar** (Invite) to create a single-use code for the other device. Send it privately. Keep the owner connected for the first admission.
4. On the other device choose **Entrar com convite** (Join with invitation), paste the code, review the server and select **Entrar** (Join). A saved server can be opened from the sidebar later.
5. Open the same voice channel on both devices. The microphone starts muted. Choose **Transmitir tela → Vídeo de teste → Iniciar teste** to send synthetic video without capturing your screen.
6. Inspect **Painel P2P → Conexão → Ver rotas** to check the paths between devices. With three devices, confirm the guests have a route to each other before the owner exits.

One voice call can be active at a time. Switching calls ends your outgoing stream and starts the new call muted. The local guide opens with **F1**. You can inspect audio devices using `Moxim.exe --audio`.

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

Copy `target/x86_64-pc-windows-gnu/release/moxim.exe` to a Windows directory. Place a compatible `ffmpeg.exe` alongside it. Moxim 1.4.2 uses FFmpeg 8.1.2 with `gfxcapture`, H.264, libx264, AMF, NVENC and QSV. Its [source bundle](https://github.com/adrianosilveira13/dTalk-releases/releases/download/v1.4.2/FFmpeg-8.1.2-source.zip) includes the build script and dependency sources. Only use binaries from sources you trust.

## Test

Run `cargo test --workspace --locked` for the default suite. On Windows, run the desktop checks in a test session with an interactive desktop. The profile test creates a disposable local profile. The navigation and call scripts need debug builds. Keep the test binary separate from your regular installation.

```powershell
./scripts/test-p2p-profile.ps1 -Executavel ./target/release/moxim.exe
./scripts/test-navigation.ps1 -Executavel ./target/debug/moxim.exe
./scripts/test-p2p.ps1 -Executavel ./target/debug/moxim.exe
```

To exercise a migration, pass `-VersaoAnterior` with a path to a previous build to the profile test. Additional opt-in tests can contact public infrastructure or exercise local audio devices. Read their requirements before running them.

## Package a Windows build

The packaging path below uses a clean Git checkout, Python 3.11+, NSIS 3, Rust with its documentation component, MinGW-w64 and an FFmpeg build with its matching `README.txt` and `LICENSE` alongside the `bin` directory. Install the Python dependency in a virtual environment. Run the Windows build first, then use the same checkout.

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install "markdown-it-py>=3,<4"
bash scripts/build_guide.sh
python scripts/package_client.py /path/to/ffmpeg/bin/ffmpeg.exe
python scripts/installer.py --test
```

The test installer uses separate registry entries and a test directory. Validate it on a disposable Windows account with `scripts/test-installer.ps1` before building a distribution installer. Running `python scripts/installer.py` locally creates the regular installer, portable library kit, source archive and checksums in `dist/`. The portable client archive is an input. To build just the library kit, first populate the Cargo cache and run `python scripts/sdk.py`.

Review [third-party notices](../NOTICE.md) before distributing any binaries. The source repository and the [distribution repository](https://github.com/adrianosilveira13/dTalk-releases) have separate purposes. Publishing a source commit does not publish an installer.

## Updates

Open **Início → Atualizações** (Home → Updates) to see whether the current installation supports signed updates. New installations with a configured key check GitHub automatically on startup. Turn off **Atualizações automáticas** to switch to manual checks. Upgrades preserve your previous choice. The portable build skips these checks.

Read [Windows updates](updates.md) for the update settings, offline tests, signing instructions and release procedure. Test builds use their own installation directory and a temporary key. A fork should choose its own application identifier and channel before distribution.

## Storage and privacy

Moxim stores a new profile in `%LOCALAPPDATA%\Moxim`. A recognized profile in `%LOCALAPPDATA%\Fluxo` remains in that location. If both contain profile data, Moxim uses the Moxim profile without merging them. Device secrets and protected history remain tied to the Windows user account. The uninstaller preserves profile data. Never attach it to an issue. Forgetting a server on the owner's only device can permanently remove administrative access.

Diagnostics are optional and local. The app can export JSON and CSV when requested. Review exports before sharing them. Refer to the [protocol security boundaries](protocol/conformance.md#security-boundaries) for transport and membership limits.

# Manga updates for Windows, Linux and macOS

Manga can install a signed update from **Settings → Updates** or **Home → Updates**. Room members and relay operators have no role in choosing which software is installed.

## Available updates

- **macOS 14+ on Apple Silicon.** The current update is [2.3.0](https://github.com/adrianosilveira13/dTalk-releases/releases/tag/v2.3.0). The 2.4.0 release keeps the signed Mac index pointing to 2.3.0. In 2.1.0 or later, choose **Manga → Check for updates** while idle. For 2.0.2, quit Manga and drag the app from the DMG to Applications. The bundle is ad hoc signed and has no Apple notarization. macOS may request Keychain access again. To receive updates in the app, use a user-owned copy at `/Applications/Manga.app` or `~/Applications/Manga.app`.
- **Linux x86-64, version 2.4.0.** Versions through 2.0.0 need one manual installation. Quit Manga from the tray, extract the [release](https://github.com/adrianosilveira13/dTalk-releases/releases/tag/v2.4.0), run `bash instalar.sh` inside the extracted folder without sudo and open Manga from the applications menu. Keep the same account and keyring. See [Manga for Linux](linux.md).
- **Windows x64, version 2.4.0.** Windows builds since 1.20.0 use the same [verification key](../installer/update-channel.json). Versions through 1.19.0 need one manual upgrade. Close the guide and quit Manga in the tray. Run `Manga-Setup-2.4.0-x64.exe` under the same account and keep your profile and server folders.
- All three editions of Manga 2 use dTalk Draft 2. Existing members can keep using their 2.0.0 invitations. Groups moving from 1.x should upgrade together and owners should issue new invitations.

## What users see

1. **Automatic updates** are enabled by default in official installations. A saved manual preference stays manual. If the setting cannot be read, checks stay manual until it is repaired. Portable copies, QA sessions and unattended peer sessions skip checks.
2. Automatic checks run at startup and every six hours. A scheduled check waits for calls, connection setup and screen capture to finish. A verified download installs when you quit. Use **Postpone installation** to postpone it for this session.
3. On [Linux](screens/updates-linux.png) and macOS, click **Check and update** while idle and stay on the page. If a newer version is available, Manga downloads, installs and reopens it. If you change pages or start a call, the download can finish but the immediate restart is canceled.
4. On Windows, or while in a call on Linux or macOS, use **Check and download**. In manual mode use **Update on exit** to install when done. **Restart and update** closes the call and any screen share before starting the update. Wait for any pending server connection and close the local Windows guide first.
5. On desktops with a system tray, closing the window can leave Manga running. Choose **Quit Manga** from the tray for a scheduled installation.

### Windows verification fails before the download

A manual installation can leave an older signed record in `Updates/verified.json`. Windows clients from 1.20.0 through 2.0.1 know the current signing key but cannot read a record written with the previous key. This can stop a check before any download starts. The same message on these versions also covers network and clock errors.

1. Check your clock and whether the [official release page](https://github.com/adrianosilveira13/dTalk-releases/releases/latest) opens. Close the local guide and choose **Quit Manga** in the tray.
2. If the current client is blocked, install [Manga 2.4.0 for Windows](https://github.com/adrianosilveira13/dTalk-releases/releases/download/v2.4.0/Manga-Setup-2.4.0-x64.exe) or later under the same Windows account. Keep the profile and server folders in place. Installing 2.0.1 alone can leave the old record in place.
3. Reopen **Settings → Updates** and use **Check and download**. On a successful check Manga writes the current signed record automatically. If it reports invalid local history, keep the file for diagnosis. Never replace keys or disable verification.

GitHub and its download infrastructure can see the network address and the requested asset. The updater sends no room identifiers, conversations, invitations, identities or access tokens. Automatic checks are optional, including for people who only use isolated rooms. Preferences and staged files live in the `Updates` directory of the [active profile](windows.md#storage-and-privacy), normally `%LOCALAPPDATA%\Manga\Updates` on Windows and `$XDG_DATA_HOME/Manga/Updates` or `~/.local/share/Manga/Updates` on Linux. Saved identities and conversations stay outside that folder.

If the download fails, the installed application stays in place. A failed installer handoff requires a deliberate retry. Close the guide, check your computer clock, open **Atualizações** and try again. If verification keeps failing, stop and [report the problem privately](../SECURITY.md). Never bypass signature verification to install a rejected update.

## How an update is verified

The client embeds the product identifier, GitHub repository and Ed25519 verification key at build time. It fetches `windows-x64.json`, `linux-x64.json` or `macos-arm64.json` from the latest stable GitHub release over HTTPS. Only GitHub and the specific release asset hosts in [download.rs](../src/updates/download.rs) are allowed redirect targets.

The manifest contains a `signed` JSON string and a lowercase hex `signature`. The signature covers the byte prefix `dTalk desktop update v1` followed by a single zero byte and the exact UTF-8 bytes of the string value. Reformatting the inner JSON changes the signature. The signed fields bind the product, repository, schema, stable channel, operating system and architecture (`windows-x86_64`, `linux-x86_64` or `macos-aarch64`), version, time window, file size and SHA-256 digest. The client derives the file path from the version.

```text
/releases/latest/download/windows-x64.json
/releases/download/vX.Y.Z/Manga-Setup-X.Y.Z-x64.exe
/releases/latest/download/linux-x64.json
/releases/latest/download/macos-arm64.json
/releases/download/vX.Y.Z/Manga-macOS-X.Y.Z-arm64.zip
/releases/download/vX.Y.Z/Manga-Linux-X.Y.Z-x86_64.tar.gz
```

The publisher still verifies that the Manga and Moxim installer filenames contain identical bytes. The alias preserves download paths. Clients using the previous key require the manual installation described above.

[Verification](../src/updates/manifest.rs) rejects expired metadata, a publication time more than five minutes ahead, a downgrade and a changed file for a previously accepted version. Metadata is limited to 16 KiB and installers to 256 MiB. A verified local record preserves the highest accepted version even after the record expires. The [download worker](../src/updates/mod.rs) checks the bytes before staging and again immediately before launching the installer. The Windows installer waits up to 60 seconds for the caller to exit. It never kills another process to replace a file.

On Windows the previous public key is restricted to authenticating local history from the official 1.4.0–1.19.0 series when the installed version is at least 1.20.0. The client still checks the version floor. Only the active key can authenticate a downloaded index or authorize a staged package. A failed validation leaves the previous record intact.

The [macOS installer](../src/updates/macos.rs) validates a private copy of the signed ZIP, checks the application identity, version and code signature, then exchanges the bundles on the same volume. It swaps back if the new installation fails verification. The profile stays outside the bundle. The DMG is for manual installs.

The [Linux installer](../src/updates/linux.rs) recognizes the running executable and its per-user launcher. It verifies a private copy of the archive and extracts only ordinary files from the expected version directory into a new staging area. It rejects links, duplicate paths, unrecognized top-level entries, oversized output and missing program files. It checks the new executable with `--version` and atomically switches the existing desktop entry. It runs no shell scripts from the package and keeps the previous installation. If interrupted after moving the files, it only reuses an identical already-verified tree. Automatic restart replaces the old process after the instance lock is released.

The manifest signature protects updates after a trusted first install. It does not provide Windows Authenticode signing, secure a compromised computer or ensure the host always serves the newest release. A network outage or missing release can delay delivery. Protect the initial installer and verification key independently.

## Test without publishing

Use the [Windows build prerequisites](windows.md#package-a-windows-build) and a Python 3.11+ virtual environment. These tests use local fixtures. The publication tests replace the GitHub CLI with a test double.

```sh
python -m pip install "cryptography>=44"
python scripts/test_release.py
cargo test --locked -p moxim --lib updates::
```

For a Windows handoff test, use two builds of the **test** installer from `python scripts/installer.py --test`. Keep each matching portable ZIP. Use [Manga 1.20.0](https://github.com/adrianosilveira13/dTalk/tree/b1b212406c71c1da0a2b7152eb9a64b7addd45a9) as the baseline. Use a separate build directory for each checkout. The fixture exercises a temporary test key. Also test the manual installer over 1.20.0 in a disposable profile.

```text
1.20.0/Manga-Teste-Instalador.exe
1.20.0/Manga-Windows-1.20.0-x64.zip
Manga-Teste-Instalador.exe
Manga-Windows-2.4.0-x64.zip
lib-tests.exe
```

Build `lib-tests.exe` from the newer checkout. Copy the library test executable printed by `cargo test --locked -p moxim --target x86_64-pc-windows-gnu --lib --no-run` and rename the copy. On a disposable Windows test account, set `$folder` to that temporary directory and run from the newer checkout.

```powershell
python scripts/test_release.py --fixture $folder
./scripts/test-update.ps1 -Folder $folder -From 1.20.0
./scripts/test-update.ps1 -Folder $folder -From 1.20.0 -Restart
```

The harness uses a temporary verification key, the newer updater with a simulated installed version and a real local NSIS installation. To test installation alongside a portable copy, run `./scripts/test-installer.ps1 -Pasta $folder -ComAvulso`. To exercise the earlier rename, place the [Fluxo 1.3.1](https://github.com/adrianosilveira13/dTalk/tree/ad0a3e13a0d1ea3d3978dc69b74ebf3b6de67f3e) test installer and ZIP under `1.3.1/` and add `-FromFluxo131` to the installer test.

The fixture generator creates a fresh key in memory. The harness uses loopback HTTPS and an isolated installation identifier. It checks locked files, the previous version, the installed client, guide, FFmpeg, microphone model and model notice hashes, preservation of an unrelated file, restart behavior and uninstall. Use only test installers that you built yourself. Keep fixtures out of release assets.

For a Linux integration test with older official packages, place the extracted 1.20.0 and 2.0.0 folders and the 2.0.0 archive in `dist/`. This test uses a temporary home with spaces and shell metacharacters, a disposable signing key and the actual per-user installer.

```sh
cargo test --locked -p moxim --lib updates::linux::tests::official_packages_with_the_real_installer_and_escaped_home -- --ignored --exact
```

## Set up a channel

The publisher uses the Linux or WSL build path. For a fork, first set `public_key` to `null` to disable checks. Replace the upstream `repository` and `product` in the channel configuration and set `package.repository` in `Cargo.toml` to your fork. Also change the Windows installation identity, storage paths, shortcuts and branding before distributing a separate client. Keep file names in the signer, client and installer consistent. Never share signing keys across independent forks.

Generate the key once on a trusted machine. Use a location outside the checkout and a strong, unique passphrase. The command writes an encrypted PKCS#8 file and prints only the public key.

```sh
python scripts/release.py keygen --key "$HOME/.dtalk-signing/windows.pem"
```

Keep a protected offline backup. Commit only the 64 lowercase hex characters of the public key as the JSON string `public_key`. Every installed build trusts the key it was built with. Changing a field on GitHub cannot change that trust. For a planned rotation, distribute a transition build through the existing trusted channel. If the key is lost or compromised, stop publishing and establish a new trusted installation path.

## Prepare and publish a release

1. Pick a strictly increasing `X.Y.Z` with three integers from 0 to 65535. Update the workspace version and lock file, Windows version resource, guide test and bundled version references. Review the [third-party notices](../NOTICE.md) and arrange the matching FFmpeg source and licensing information. Cache the [verified voice model](windows.md#voice-model) before packaging.
2. Commit the reviewed source on `main`. From a clean checkout run the local preparation and verification steps. These commands do not upload release assets.

```sh
python scripts/voice_model.py
python scripts/release.py prepare --linux --key "$HOME/.dtalk-signing/windows.pem" --ffmpeg /path/to/ffmpeg/bin/ffmpeg.exe
python scripts/release.py verify --linux
```

For the optional developer downloads, use the same checkout. Install the GNU Windows and musl Linux targets with their C cross-compilers. Build both relay executables under the top-level target directory.

```sh
cargo build --manifest-path mesh/relay/Cargo.toml --target-dir target --locked --release --target x86_64-pc-windows-gnu
cargo build --manifest-path mesh/relay/Cargo.toml --target-dir target --locked --release --target x86_64-unknown-linux-musl
python scripts/package_relay.py
```

3. Test the exact build. Publish the matching source tag so that the versioned links to the source and protocol resolve. Use English for release screenshots and capture only synthetic accounts. Verify that `dist/release-commit.txt` identifies the intended source commit and that the public source repository has that commit on `main`. Write English release notes outside the checkout, including any compatibility and third-party source information.
4. **Only when ready for public distribution**, authenticate the GitHub CLI as the release repository owner. The following command creates a real draft, uploads the installers and signed manifests, downloads both for verification, then publishes the draft as the latest stable release. Use `--gh` to select an account-specific CLI wrapper when needed.

```sh
python scripts/release.py publish --linux --portable --notes "$HOME/manga-release-notes.md" --ffmpeg-source /path/to/FFmpeg-8.1.4-source.zip
```

With `--portable`, the publisher checks the ZIP contents against the installer manifest and compares the executable and guide to the local build. Every release includes a SHA-256 list covering all other assets. The publisher checks each downloaded file against the digest computed before upload.

With `--developer-tools`, also upload the source archive, protocol SDK and private relay ZIP. Before upload the publisher compares both source ZIPs with fresh archives from the checkout and verifies the relay executables, guides and license notices against the build tree.

With `--linux`, include the matching x86-64 archive, its SHA-256 file and the signed `linux-x64.json` manifest. The publisher checks the archive layout, executable, model and notices, downloads the draft assets and verifies the digests before publication. The FFmpeg archive contains the matching sources, dependency notices, build script and checksums. A failed check leaves the draft unpublished for inspection.

## Check the live channel

After publication, run this opt-in check from the matching source revision on each supported platform. It contacts GitHub, simulates a client with an older version, verifies the signed installer in a temporary directory, then checks that this version is up to date. It never launches the installer.

```sh
cargo test --locked -p moxim --lib updates::tests::published_release_matches_this_build -- --ignored --exact
```

## Three-platform release with a separate signing computer

Build all three packages from the same revision. Keep the Windows setup executable, Linux archive and Mac updater ZIP together in `dist`. Create the offline kit with `python scripts/sign_desktop.py kit`. Extract it on the signing machine, compare the listed hashes with the release assets, and run `python scripts/sign_desktop.py sign` using Python 3.11+ and cryptography 41+. The encrypted PEM and its password stay on the signing computer. Return only the ZIP containing the three signed indices.

On the build machine run `python scripts/sign_desktop.py verify --zip <returned-zip>`. This checks each signature against the embedded public key and each digest against the local packages before writing the three JSON files. Upload all three indices to the same draft as the verified binaries, legacy Windows filename, Mac DMG, source, notices and checksums. Check all uploaded digests and download the indices again before promoting the draft. The older Windows/Linux-only publish command does not include the Mac artifacts.

# Manga updates for Windows

Manga, the dTalk reference client for Windows, has an optional updater. dTalk rooms, relay operators and other clients have no role in choosing which software a device installs. A client in another language can use its own release system.

**Upgrading to 2.0.0.** The [verification key](../installer/update-channel.json) introduced in 1.20.0 is still in use. Installed 1.20.0 clients can use the updater. Clients through 1.19.0 require a manual upgrade. Close the guide and quit Manga in the tray. Run `Manga-Setup-2.0.0-x64.exe` from the [official release](https://github.com/adrianosilveira13/dTalk-releases/releases/tag/v2.0.0) using the same account. Keep your profile and server folders. Everyone must upgrade to connect. Portable Windows and [Linux packages](linux.md) require manual updates.

## What users see

1. Install an official Windows x64 build that includes the verification key. Older builds without the updater need this one manual installation. The portable ZIP, QA sessions and unattended peer sessions skip update checks.
2. Starting with 1.4.2, new installations enable automatic updates without a first-run prompt. Change **Atualizações automáticas** under **Início → Atualizações** (Home → Updates). A saved manual preference stays manual. If the preference exists but cannot be read, checks stay manual until the setting is repaired.
3. Automatic mode checks GitHub at startup and every six hours. A scheduled check waits for calls, connection setup and capture to finish. Manual mode contacts GitHub when the user selects **Verificar e baixar** (check and download).
4. When a download is ready, automatic mode schedules installation for normal exit. **Adiar instalação** postpones it for this session. In manual mode choose **Atualizar ao sair** to install on exit. Downloading and scheduling leave calls and streams running.
5. **Reiniciar e atualizar** is available during a call or screen share. The normal exit path shuts down voice and capture before launching the installer with restart enabled. Wait for any pending server connection to finish and close the local help viewer first.

Starting with 1.12.0, closing the main window with **X** or **Alt + F4** leaves the application in the notification area. The update waits for **Sair do Manga** in the tray menu. **Reiniciar e atualizar** quits and restarts immediately. The connection check has its own setting and waits for update downloads.

If an older client reports a verification error with the current channel, follow the manual upgrade above. Never replace the trusted key in a running client or bypass verification.

GitHub and its download infrastructure can see the network address and the requested asset. The updater sends no room identifiers, conversations, invitations, identities or access tokens. Automatic checks are optional, including for people who only use isolated rooms. Preferences and staged files live in the `Updates` directory of the [active profile](windows.md#storage-and-privacy), normally `%LOCALAPPDATA%\Manga\Updates`. Saved identities and conversations stay outside that folder.

If the download fails, the installed application stays in place. A failed installer handoff requires a deliberate retry. Close the guide, check your computer clock, open **Atualizações** and try again. If verification keeps failing, stop and [report the problem privately](../SECURITY.md). Never bypass signature verification to install a rejected update.

## How an update is verified

The client embeds the product identifier, GitHub repository and Ed25519 verification key at build time. It fetches `windows-x64.json` from the latest stable GitHub release over HTTPS. Only GitHub and the specific release asset hosts in [download.rs](../src/updates/download.rs) are allowed redirect targets.

The manifest contains a `signed` JSON string and a lowercase hex `signature`. The signature covers the byte prefix `dTalk desktop update v1` followed by a single zero byte and the exact UTF-8 bytes of the string value. Reformatting the inner JSON changes the signature. The signed fields bind the product, repository, schema, stable channel, Windows x64 target, version, time window, file size and SHA-256 digest. The client derives the file path from the version.

```text
/releases/latest/download/windows-x64.json
/releases/download/vX.Y.Z/Manga-Setup-X.Y.Z-x64.exe
```

The publisher still verifies that the Manga and Moxim installer filenames contain identical bytes. The alias preserves download paths. Clients using the previous key require the manual installation described above.

[Verification](../src/updates/manifest.rs) rejects expired metadata, a publication time more than five minutes ahead, a downgrade and a changed file for a previously accepted version. Metadata is limited to 16 KiB and installers to 256 MiB. A verified local record preserves the highest accepted version even after the record expires. The [download worker](../src/updates/mod.rs) checks the bytes before staging and again immediately before launching the installer. The installer waits up to 60 seconds for the caller to exit. It never kills another process to replace a file.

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
Manga-Windows-2.0.0-x64.zip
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
python scripts/release.py prepare --key "$HOME/.dtalk-signing/windows.pem" --ffmpeg /path/to/ffmpeg/bin/ffmpeg.exe
python scripts/release.py verify
./scripts/build_linux.sh
```

For the optional developer downloads, use the same checkout. Install the GNU Windows and musl Linux targets with their C cross-compilers. Build both relay executables under the top-level target directory.

```sh
cargo build --manifest-path mesh/relay/Cargo.toml --target-dir target --locked --release --target x86_64-pc-windows-gnu
cargo build --manifest-path mesh/relay/Cargo.toml --target-dir target --locked --release --target x86_64-unknown-linux-musl
python scripts/package_relay.py
```

3. Test the exact build. Publish the matching source tag so that the versioned links to the source and protocol resolve. Use English for release screenshots and capture only synthetic accounts. Verify that `dist/release-commit.txt` identifies the intended source commit and that the public source repository has that commit on `main`. Write English release notes outside the checkout, including any compatibility and third-party source information.
4. **Only when ready for public distribution**, authenticate the GitHub CLI as the release repository owner. The following command creates a real draft, uploads the installer and signed manifest, downloads both for verification, then publishes the draft as the latest stable release. Use `--gh` to select an account-specific CLI wrapper when needed.

```sh
python scripts/release.py publish --linux --portable --notes "$HOME/manga-release-notes.md" --ffmpeg-source /path/to/FFmpeg-8.1.2-source.zip
```

With `--portable`, the publisher checks the ZIP contents against the installer manifest and compares the executable and guide to the local build. Every release includes a SHA-256 list covering all other assets. The publisher checks each downloaded file against the digest computed before upload.

With `--developer-tools`, also upload the source archive, protocol SDK and private relay ZIP. Before upload the publisher compares both source ZIPs with fresh archives from the checkout and verifies the relay executables, guides and license notices against the build tree.

With `--linux`, include the matching x86-64 archive and its SHA-256 file. The publisher checks the archive layout, executable, model and notices, downloads the draft assets and verifies the digests before publication. The FFmpeg archive contains the matching sources, dependency notices, build script and checksums. A failed check leaves the draft unpublished for inspection.

## Check the live channel

After publication, run this opt-in check from the matching source revision. It contacts GitHub, simulates a client with an older version, verifies the signed installer in a temporary directory, then checks that this version is up to date. It never launches the installer.

```sh
cargo test --locked -p moxim --lib updates::tests::published_release_matches_this_build -- --ignored --exact
```

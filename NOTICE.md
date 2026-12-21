# Licenses and assets

The [MIT License](LICENSE) covers the dTalk specification, original source code, reference application code, examples, scripts and documentation. The [original protocol notice](licenses/Protocolo.txt) remains with the portable library and protocol kit.

Third-party components retain their own terms. The repository contains these notices.

| Component | Notice |
| --- | --- |
| Unicode CLDR 49 and Unicode Character Database 18 data for text emoji | [Unicode License v3](licenses/Unicode.txt) |
| Manrope font | [Manrope](licenses/Manrope.txt) |
| Droid Sans Fallback for CJK text | [Droid Sans Fallback](licenses/DroidSansFallback.txt) |
| Space Grotesk font | [Space Grotesk](licenses/SpaceGrotesk.txt) |
| Phosphor icons and Rust integration | [Phosphor](licenses/Phosphor.txt) and [egui-phosphor](licenses/egui-phosphor.txt) |
| Standalone relay dependencies | [musl](mesh/relay/LICENSE-musl.txt) and [rustls-cert-utils](mesh/relay/LICENSE-rustls-cert-utils.txt) |
| Profile backup dependencies | [bech32 0.9.1](licenses/rust/LICENSE-bech32.txt) and [cookie-factory 0.3.3](licenses/rust/LICENSE-cookie-factory.txt) |

The desktop illustration is described in the [artwork record](docs/artwork.txt). The code license does not grant rights to third-party brands. If you distribute a fork, replace the application name, icon and branding with your own.

The Manga desktop client embeds eight notification recordings from `assets/sounds`. The code license does not cover the recordings. Manga decodes them with [nanomp3 and nanomp3-core 0.2.0](https://github.com/robbie01/nanomp3). The installer includes the decoder license notices in `licencas/dependencias.txt`.

Manga imports soundboard recordings using the unmodified [Symphonia](https://docs.rs/crate/symphonia/0.6.1/source/) libraries under MPL-2.0. Source archives for each component and version listed in [Cargo.lock](Cargo.lock) are available from [crates.io](https://crates.io/crates/symphonia/versions) at `https://crates.io/api/v1/crates/<name>/<version>/download`. Run `cargo fetch --locked` for a local copy. The installed notices in `licencas/dependencias.txt` list the components and their licenses.

Manga uses [sew-noise 0.11.11](https://docs.rs/crate/sew-noise/0.11.11/source/PROVENANCE.md) for local microphone filtering. The installer includes [DeepFilterNet3 low-latency weights](https://github.com/Rikorose/DeepFilterNet/tree/978576aa8400552a4ce9730838c635aa30db5e61/models) by Hendrik Schröter and the DeepFilterNet authors, distributed under MIT or Apache-2.0. Alakazam Labs converted the weights to NNEF. The [versioned archive](https://github.com/Alakazam-211/sew-releases/releases/download/v0.11.11/sew-dfn3-0.11.11.tar.gz) contains the model and its notices. The [packaging helper](scripts/voice_model.py) pins both SHA-256 digests and includes the notices in `licencas/DeepFilterNet3.txt`. The built-in fallback uses [nnnoiseless](https://github.com/jneem/nnnoiseless), a Rust port of [RNNoise](https://github.com/xiph/rnnoise) with its weights. Its BSD-3-Clause terms are in `licencas/dependencias.txt`.

Manga uses [Sonora 0.3.0](https://github.com/dignifiedquire/sonora/tree/1632d47c1e77d0857f9145bd175134b348541e11) for acoustic echo cancellation (AEC3) and adaptive digital gain (AGC2). The [BSD-3-Clause license](https://github.com/dignifiedquire/sonora/blob/1632d47c1e77d0857f9145bd175134b348541e11/LICENSE) credits the WebRTC Project authors, Arun Raghavan and contributors, and dignifiedquire. The installer includes the shared license in `licencas/dependencias.txt`.

Manga uses a subset of Unicode CLDR annotations and Unicode emoji data © 1991–2026 Unicode, Inc. See [the generator](scripts/emoji_catalog.py) and the [Unicode notice](licenses/Unicode.txt). The glyphs are drawn using fonts on the device.

Manga starts FFmpeg as a separate executable. The 2.2.0 Windows evaluation bundle uses FFmpeg 8.1.4 under GPL version 3 or later. The matching source archive for this build is `FFmpeg-8.1.4-source.zip`. The archive includes x264, Intel VPL, AMD AMF and NVIDIA codec headers. The installer includes the applicable notices in its `licencas` directory. Review the notices and source requirements for the particular binaries you distribute.

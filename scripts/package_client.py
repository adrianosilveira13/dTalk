#!/usr/bin/env python3
"""Build the Windows client, source and portable library archives."""
from __future__ import annotations

import argparse
import hashlib
import subprocess
import tomllib
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

from notices import ROOT, command, rust_notices
import voice_model

VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf8"))["workspace"]["package"]["version"]
PORTABLE = f"Manga-Windows-{VERSION}-x64.zip"
CHECKSUMS = f"SHA256SUMS-{VERSION}.txt"


def check_embedded_channel(executable: Path):
    """Catch a stale Cargo cache or a portable ZIP built for another release channel."""
    expected = (ROOT / "installer/update-channel.json").read_bytes()
    # The Rust updater embeds the exact UTF-8 file using include_str!. This is a
    # packaging consistency check. The updater authenticates downloads separately.
    if not expected.strip() or expected not in executable.read_bytes():
        raise ValueError("The executable has a different update channel. Rebuild in a clean target directory.")


def rust_sources():
    """Prefer Git's tracked list. Standalone source ZIPs include a fixed manifest."""
    if (ROOT / ".git").exists():
        raw = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT)
        names = raw.decode("utf-8").strip("\0").split("\0")
    else:
        names = (ROOT / "MANIFEST.txt").read_text(encoding="utf8").splitlines()
    allowed = {".gitattributes", ".gitignore", "Cargo.lock", "Cargo.toml", "README.md", "build.rs",
               "LICENSE", "CONTRIBUTING.md", "SECURITY.md", "NOTICE.md"}
    folders = {"assets", "src", "tests", "examples", "mesh", "protocol",
               "licenses", "scripts", "docs", "installer"}
    suffixes = {".rs", ".toml", ".txt", ".md", ".sh", ".ps1", ".nsi", ".py", ".html",
                ".tsv", ".nsh", ".svg", ".png", ".ttf", ".ico", ".rc", ".css", ".js", ".mjs"}
    data = {"installer/update-channel.json", "mesh/tests/vectors.json", "docs/protocol/schema.json", "tests/network-lab/Cargo.lock",
            "mesh/relay/Cargo.lock"}
    # Include only the three native macOS bridge sources used by build.rs.
    data.update({"src/macos/audio.m", "src/macos/desktop.m", "src/macos/screen.m"})
    data.add("tests/data/chat.mp4")  # Synthetic fixture generated for the chat preview tests.
    data.update("assets/sounds/" + sound + ".mp3" for sound in (
        "channeljoin", "conected", "disconnect", "microphone_on", "microphone_off",
        "streamopenning", "streamclossing", "private_message",
    ))
    for name in sorted(names):
        path = ROOT / name
        if not path.is_file() or path.is_symlink() or not path.resolve().is_relative_to(ROOT):
            raise ValueError(f"Missing or unsafe source path: {name}")
        if name not in allowed and name not in data:
            if (name.split("/")[0] not in folders or path.suffix not in suffixes
                    or ".." in name or "\\" in name or ":" in name):
                raise ValueError(f"Review {name} before including it in a distribution")
        yield path


def check_zip(path: Path):
    with ZipFile(path) as archive:
        bad = archive.testzip()
        if bad is not None:
            raise ValueError(f"Damaged file: {bad}")
        for info in archive.infolist():
            name = Path(info.filename)
            if name.is_absolute() or ".." in name.parts or name.name in (
                "perfil.json", "salas.json", "ui-events.log", ".env"
            ):
                raise ValueError(f"Unexpected content: {name}")


def source_zip(destination: Path) -> Path:
    source = destination / f"Manga-fonte-{VERSION}.zip"
    with ZipFile(source, "w", compression=ZIP_DEFLATED, compresslevel=6) as archive:
        manifest = []
        for item in rust_sources():
            relative = item.relative_to(ROOT).as_posix()
            archive.write(item, "Manga-fonte/" + relative)
            manifest.append(relative)
        archive.writestr("Manga-fonte/MANIFEST.txt", "".join(name + "\n" for name in manifest))
    return source


def write_hashes(destination: Path, *packages: Path):
    hashes = []
    for package in packages:
        if package.suffix == ".zip":
            check_zip(package)
        with package.open("rb") as f:
            digest = hashlib.file_digest(f, "sha256").hexdigest()
        hashes.append(f"{digest}  {package.name}\n")
        print(f"{package.name}  {package.stat().st_size / 1e6:.2f} MB")
    (destination / CHECKSUMS).write_text("".join(hashes), encoding="ascii")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ffmpeg", type=Path, help="Path to bin/ffmpeg.exe with README.txt and LICENSE in its parent distribution")
    parser.add_argument("--output", "--destino", type=Path, default=ROOT / "dist")
    parser.add_argument("--target", "--alvo", choices=["x86_64-pc-windows-msvc", "x86_64-pc-windows-gnu"],
                        default="x86_64-pc-windows-gnu")
    args = parser.parse_args()
    codec = args.ffmpeg.resolve(strict=True)
    ff_root = codec.parent.parent
    app = ROOT / "target" / args.target / "release" / "moxim.exe"
    check_embedded_channel(app)
    voice_files = voice_model.packaged_files()
    args.output.mkdir(parents=True, exist_ok=True)
    source = source_zip(args.output)
    portable = args.output / PORTABLE
    guide = ROOT / "dist" / "GuiaManga.exe"
    if not guide.is_file():
        raise FileNotFoundError("Build the local guide with scripts/build_guide.sh before packaging.")
    with ZipFile(portable, "w", compression=ZIP_DEFLATED, compresslevel=6) as archive:
        archive.write(app, "Manga/Manga.exe")
        archive.write(guide, "Manga/GuiaManga.exe")
        archive.write(codec, "Manga/ffmpeg.exe")
        for name, content in voice_files.items():
            archive.writestr(f"Manga/{name}", content)
        archive.write(ROOT / "docs/pt-BR/LEIA-ME.txt", "Manga/LEIA-ME.txt")
        archive.write(ROOT / "docs/quickstart.txt", "Manga/Quickstart.txt")
        archive.write(ROOT / "LICENSE", "Manga/licencas/dTalk-MIT.txt")
        archive.write(ff_root / "README.txt", "Manga/licencas/FFmpeg-README.txt")
        archive.write(ff_root / "LICENSE", "Manga/licencas/FFmpeg-GPL.txt")
        for p in sorted((ROOT / "licenses").glob("*.txt")):
            archive.write(p, f"Manga/licencas/{p.name}")
        archive.writestr("Manga/licencas/dependencias.txt", rust_notices(args.target))
        std = Path(command("rustc", "--print", "sysroot")) / "share/doc/rust"
        archive.write(std / "COPYRIGHT-library.html", "Manga/licencas/Rust/COPYRIGHT-library.html")
        for p in sorted((std / "licenses").glob("*.txt")):
            archive.write(p, f"Manga/licencas/Rust/licenses/{p.name}")
    from sdk import sdk_zip
    write_hashes(args.output, portable, source, sdk_zip(args.output))


if __name__ == "__main__":
    main()

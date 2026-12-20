#!/usr/bin/env python3
"""Stage the native application, sign inside out, and create a drag-install disk image."""
from __future__ import annotations

import hashlib
import os
import plistlib
import shutil
import subprocess
import tempfile
import tomllib
from pathlib import Path

import voice_model
from notices import ROOT, command, rust_notices

TARGET = "aarch64-apple-darwin"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
NAME = f"Manga-macOS-{VERSION}-arm64"
FFMPEG = ROOT / "target/ffmpeg-9.1"
SIGN = os.environ.get("MANGA_SIGN_IDENTITY", "-")
DIST = ROOT / "dist"


def run(*args):
    subprocess.run(args, check=True, cwd=ROOT)


def icon(temp: Path, resources: Path):
    icons = temp / "Manga.iconset"
    icons.mkdir()
    for n in [16, 32, 128, 256, 512]:
        for scale in [1, 2]:
            suffix = "@2x" if scale == 2 else ""
            path = icons / f"icon_{n}x{n}{suffix}.png"
            command("sips", "-s", "format", "png", "-z", str(n*scale), str(n*scale),
                    "assets/manga.svg", "--out", str(path))
    run("iconutil", "-c", "icns", icons, "-o", resources / "Manga.icns")


def notices(res: Path):
    folder = res / "licencas"
    folder.mkdir()
    for f in (ROOT / "licenses").glob("*.txt"):
        shutil.copyfile(f, folder / f.name)
    shutil.copyfile(ROOT / "LICENSE", folder / "dTalk-MIT.txt")
    shutil.copyfile(ROOT / "NOTICE.md", folder / "NOTICE.md")
    (folder / "dependencias.txt").write_text(rust_notices(TARGET), encoding="utf-8")
    rust = Path(command("rustc", "--print", "sysroot")) / "share/doc/rust"
    shutil.copytree(rust / "licenses", folder / "Rust/licenses")
    shutil.copyfile(rust / "COPYRIGHT-library.html", folder / "Rust/COPYRIGHT-library.html")
    for name, data in voice_model.packaged_files().items():
        (res / name).write_bytes(data)
    # FFmpeg is an independent LGPL executable. Include its exact, unmodified
    # source tarball and the build recipe alongside the copyright notices.
    ff = folder / "FFmpeg"
    ff.mkdir()
    for src in [FFMPEG / "COPYING.LGPLv2.1", FFMPEG / "LICENSE.md",
                FFMPEG.with_name(FFMPEG.name + ".tar.xz"), ROOT / "scripts/ffmpeg_macos.sh"]:
        shutil.copyfile(src, ff / src.name)


def stage(temp: Path, app: Path):
    src = ROOT / "target/release/moxim"
    if command(src, "--version") != f"Manga {VERSION}":
        raise ValueError("Unexpected Manga version")
    contents = app / "Contents"
    exe = contents / "MacOS"
    res = contents / "Resources"
    exe.mkdir(parents=True)
    res.mkdir()
    for name, binary in [("Manga", src), ("ffmpeg", FFMPEG / "ffmpeg")]:
        if command("lipo", "-archs", binary) != "arm64":
            raise ValueError(f"Expected arm64 for {name}")
        if any(not line.strip().startswith(("/usr/lib/", "/System/Library/"))
               for line in command("otool", "-L", binary).splitlines()[1:]):
            raise ValueError(f"Unexpected dynamic dependency for {name}")
        shutil.copyfile(binary, exe / name)
        (exe / name).chmod(0o755)
    plist = dict(
        CFBundleIdentifier="io.github.adrianosilveira13.Manga",
        CFBundleName="Manga", CFBundleDisplayName="Manga", CFBundleExecutable="Manga",
        CFBundleVersion=VERSION, CFBundleShortVersionString=VERSION, CFBundlePackageType="APPL",
        CFBundleDevelopmentRegion="pt-BR", CFBundleLocalizations=["pt-BR","en","es","fr","zh-Hans","ja"],
        CFBundleIconFile="Manga.icns", CFBundleInfoDictionaryVersion="6.0",
        LSMinimumSystemVersion="14.0", LSApplicationCategoryType="public.app-category.social-networking",
        NSHighResolutionCapable=True, NSPrincipalClass="NSApplication",
        NSMicrophoneUsageDescription="O Manga usa o microfone para o teste de áudio e as chamadas de voz.",
        NSAudioCaptureUsageDescription="O Manga compartilha o áudio dos outros aplicativos quando você ativa Som do Mac.",
        NSScreenCaptureUsageDescription="O Manga transmite a janela ou tela que você escolher em uma chamada.",
        NSLocalNetworkUsageDescription="O Manga se conecta a outros participantes de servidores dTalk na rede local.",
    )
    (contents / "Info.plist").write_bytes(plistlib.dumps(plist))
    icon(temp, res)
    notices(res)
    shutil.copyfile(ROOT / "docs/pt-BR/macos.txt", res / "Manga.txt")
    shutil.copyfile(ROOT / "docs/pt-BR/metricas.md", res / "Metricas.txt")
    for name in ["local-privacy.md", "network-privacy.md", "quickstart.txt"]:
        shutil.copyfile(ROOT / "docs" / name, res / name)
    run("plutil", "-lint", contents / "Info.plist")
    for item in [exe / "ffmpeg", app]:
        run("codesign", "--force", "--sign", SIGN, "--timestamp=none", item)
    run("codesign", "--verify", "--strict", "--deep", app)
    run(exe / "Manga", "--version")


def package():
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=DIST) as temp:
        temp = Path(temp)
        image = temp / "image"
        app = image / "Manga.app"
        stage(temp, app)
        # The updater needs the signed app only, without the drag-install alias.
        archive = temp / f"{NAME}.zip"
        run("/usr/bin/ditto", "-c", "-k", "--norsrc", "--keepParent", app, archive)
        run("/usr/bin/unzip", "-tq", archive)
        with archive.open("rb") as stream:
            zipped = hashlib.file_digest(stream, "sha256").hexdigest()
        (image / "Applications").symlink_to("/Applications")
        dmg = temp / f"{NAME}.dmg"
        run("hdiutil", "create", "-volname", f"Manga {VERSION}", "-srcfolder", image,
            "-format", "UDZO", "-fs", "HFS+", dmg)
        run("hdiutil", "verify", dmg)
        with dmg.open("rb") as stream:
            checksum = hashlib.file_digest(stream, "sha256").hexdigest()
        dest = DIST / app.name
        if dest.is_symlink():
            raise ValueError("Refusing to replace a symbolic link")
        if dest.exists():
            if not (dest / "Contents/Info.plist").is_file() or plistlib.loads(
                    (dest / "Contents/Info.plist").read_bytes()).get("CFBundleIdentifier") != "io.github.adrianosilveira13.Manga":
                raise ValueError("Unexpected app in the build output")
            dest.rename(temp / "previous.app")
        app.rename(dest)
        archive.replace(DIST / archive.name)
        (DIST / f"{archive.name}.sha256").write_text(f"{zipped}  {archive.name}\n", encoding="ascii")
        dmg.replace(DIST / dmg.name)
        (DIST / f"{dmg.name}.sha256").write_text(f"{checksum}  {dmg.name}\n", encoding="ascii")
        print(dest, DIST / dmg.name, checksum, sep="\n")


if __name__ == "__main__":
    package()

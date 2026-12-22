#!/usr/bin/env python3
"""Run a local interactive chat preview or package it separately for Linux or Windows."""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import mmap
import os
from pathlib import Path
import shutil
import subprocess
import sys
import wave
from tempfile import TemporaryDirectory
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile

from notices import ROOT, command, rust_notices
from test_desktop import LOOPBACK
import voice_model

VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf8"))["workspace"]["package"]["version"]


LINUX = b"\x7fELF\x02\x01"
WINDOWS = b"MZ"
MACOS = b"\xcf\xfa\xed\xfe"


def check_client(binary: Path, magic: bytes):
    if binary.parent.name not in {"debug", "chat-preview"}:
        raise ValueError("Build the chat-preview or debug client first")
    with binary.open("rb") as f:
        if f.read(len(magic)) != magic:
            raise ValueError("Expected the corresponding native desktop binary")
        with mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as program:
            for flag in (b"p2p-chat-preview", b"p2p-chat-review", b"qa-review-request"):
                if program.find(flag) < 0:
                    raise ValueError("Build the chat-preview or debug client first")
            if program.find(VERSION.encode("ascii")) < 0:
                raise ValueError(f"Build the client for Manga {VERSION} first")


def build_launcher(app: Path, ext: str, target: str | None = None) -> Path:
    launcher = app / ("Experimentar-Manga" + ext)
    env = dict(os.environ, MANGA_PREVIEW_ROOM=json.dumps(LOOPBACK), MANGA_PREVIEW_VERSION=VERSION)
    platform = ["--target", target] if target else []
    subprocess.run(["rustc", "--edition", "2024", *platform, "-Dwarnings", "-O",
                    "-Cstrip=symbols", "--remap-path-prefix", f"{Path.home()}=/build",
                    ROOT / "scripts/chat_preview.rs", "-o", launcher], check=True, env=env)
    return launcher


def run_native(binary: Path):
    # Use the native toolchain. No packaging tools, updater configuration,
    # installed application, or redistribution of a debug build required.
    magic = {"linux": LINUX, "darwin": MACOS, "win32": WINDOWS}.get(sys.platform)
    if not magic:
        raise ValueError("Use a native Linux, Windows or macOS development build")
    check_client(binary, magic)
    ext = ".exe" if sys.platform == "win32" else ""
    with TemporaryDirectory(prefix="chat-preview-", dir=binary.parent) as tmp:
        app = Path(tmp)
        resources = app / "recursos"
        resources.mkdir()
        shutil.copy2(binary, resources / ("Manga-QA" + ext))
        launcher = build_launcher(app, ext)
        subprocess.run([launcher], check=True, cwd=app)


def sample_folder(app: Path):
    """Synthetic files to try the folder picker and private transfers offline."""
    root = app / "Amostras" / "Circuito do Vale"
    for number in (1, 2):
        folder = root / f"Etapa {number}"
        folder.mkdir(parents=True)
        (folder / "Pista.txt").write_text(f"Etapa {number} · pista de exemplo\n", encoding="utf8")
    practice = root / "Treino"
    practice.mkdir()
    (practice / "Tempos.csv").write_text("Volta,Segundos\n1,86\n2,82\n3,80\n", encoding="utf8")
    (practice / "Notas.txt").write_text("Volta mais rápida na terceira tentativa.\n", encoding="utf8")
    (root / "Guia.txt").write_text(
        "Escolha uma etapa ou só o áudio em Treino. Os arquivos são fictícios.\n", encoding="utf8")
    # Two minutes of PCM exceed the channel attachment limit. Write one
    # second at a time and use quiet, short tones at fifteen-second intervals.
    rate = 48000
    pulse = b"".join(int(2600 * math.sin(math.tau * 440 * k / rate) *
                         math.sin(math.pi * k / 12000) ** 2).to_bytes(2, "little", signed=True)
                     for k in range(12000))
    with wave.open(str(practice / "Volta.wav"), "wb") as audio:
        audio.setparams((1, 2, rate, 0, "NONE", "uncompressed"))
        for second in range(120):
            audio.writeframesraw(pulse.ljust(2 * rate, b"\0") if second % 15 == 0 else bytes(2 * rate))


def stage(app: Path, binary: Path, codec: Path | None):
    windows = codec is not None
    target = "x86_64-pc-windows-gnu" if windows else "x86_64-unknown-linux-gnu"
    ext = ".exe" if windows else ""
    check_client(binary, WINDOWS if windows else LINUX)
    resources = app / "recursos"
    licenses = resources / "licencas"
    licenses.mkdir(parents=True)
    client = resources / ("Manga-QA" + ext)
    strip = "x86_64-w64-mingw32-strip" if windows else "strip"
    subprocess.run([strip, "--strip-unneeded", binary, "-o", client], check=True)
    client.chmod(0o755)
    if b"p2p-chat-preview" not in client.read_bytes():
        raise ValueError("The packaged client cannot open the preview")
    if codec is not None:
        shutil.copyfile(codec, resources / "ffmpeg.exe")
        dist = codec.parent.parent
        shutil.copyfile(dist / "README.txt", licenses / "FFmpeg-README.txt")
        shutil.copyfile(dist / "LICENSE", licenses / "FFmpeg-GPL.txt")
    for name, data in voice_model.packaged_files().items():
        (resources / name).write_bytes(data)
    shutil.copyfile(ROOT / "LICENSE", licenses / "dTalk-MIT.txt")
    shutil.copyfile(ROOT / "NOTICE.md", licenses / "NOTICE.md")
    for source in (ROOT / "licenses").glob("*.txt"):
        shutil.copyfile(source, licenses / source.name)
    std = Path(command("rustc", "--print", "sysroot")) / "share/doc/rust"
    (licenses / "Rust/licenses").mkdir(parents=True)
    shutil.copyfile(std / "COPYRIGHT-library.html", licenses / "Rust/COPYRIGHT-library.html")
    for source in (std / "licenses").glob("*.txt"):
        shutil.copyfile(source, licenses / "Rust/licenses" / source.name)
    (licenses / "dependencias.txt").write_text(rust_notices(target), encoding="utf8")
    shutil.copyfile(ROOT / "docs/pt-BR/avaliacao-chat.md", app / "LEIA-ME.txt")
    sample_folder(app)
    return build_launcher(app, ext, target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--ffmpeg", type=Path, help="Supply the Windows distribution's bin/ffmpeg.exe to target Windows")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--run", action="store_true", help="Run a native development client in a disposable profile")
    args = parser.parse_args()
    if args.run:
        if args.output or args.ffmpeg:
            parser.error("--run uses a temporary directory and finds FFmpeg on PATH")
        run_native(args.binary.resolve(strict=True))
        return
    os_name = "Windows" if args.ffmpeg else "Linux"
    name = f"Previa-Manga-{os_name}-{VERSION}"
    output = (args.output or ROOT / "dist" / f"avaliacao-{VERSION}").resolve()
    output.mkdir(parents=True, exist_ok=True)
    dest = output / name
    if dest.is_symlink():
        raise ValueError(f"Refusing to follow a symbolic link at {dest}")
    with TemporaryDirectory(dir=output) as tmp:
        app = Path(tmp) / name
        launcher = stage(app, args.binary.resolve(strict=True), args.ffmpeg)
        zip_path = Path(tmp) / (name + ".zip")
        with ZipFile(zip_path, "w", compression=ZIP_DEFLATED, compresslevel=5) as archive:
            for path in sorted(app.rglob("*")):
                if path.is_file():
                    archive.write(path, path.relative_to(tmp))
        with ZipFile(zip_path) as archive:
            if archive.testzip():
                raise ValueError("Preview archive verification failed")
        with zip_path.open("rb") as f:
            digest = hashlib.file_digest(f, "sha256").hexdigest()
        # Replace only our own files, never recursively clear the destination.
        dest.mkdir(exist_ok=True)
        for path in sorted(app.rglob("*")):
            target = dest / path.relative_to(app)
            if target.is_symlink():
                raise ValueError(f"Unexpected symbolic link at {target}")
            if path.is_dir():
                target.mkdir(exist_ok=True)
            else:
                path.replace(target)
        zip_path.replace(output / zip_path.name)
        checksum = Path(tmp) / (zip_path.name + ".sha256")
        checksum.write_text(f"{digest}  {zip_path.name}\n", encoding="ascii")
        checksum.replace(output / checksum.name)
        print(f"Run {dest / launcher.name}")
        print(f"{digest}  {zip_path.name}")


if __name__ == "__main__":
    main()

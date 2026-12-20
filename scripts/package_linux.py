#!/usr/bin/env python3
"""Package a native x86-64 Manga build without copying a user profile or system codecs."""
from __future__ import annotations

import argparse
import gzip
import hashlib
import os
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
from pathlib import Path

import voice_model
from notices import ROOT, command, rust_notices

TARGET = "x86_64-unknown-linux-gnu"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf8"))["workspace"]["package"]["version"]
NAME = f"Manga-Linux-{VERSION}-x86_64"


def stage(binary: Path, app: Path):
    with binary.open("rb") as stream:
        header = stream.read(20)
    if not header.startswith(b"\x7fELF\x02\x01") or header[18:20] != b"\x3e\x00":
        raise ValueError("Expected a native Linux x86-64 executable")
    version = subprocess.check_output([binary.resolve(), "--version"], text=True, timeout=10).strip()
    if version != f"Manga {VERSION}":
        raise ValueError("Expected the current Manga release")
    app.mkdir()
    shutil.copyfile(binary, app / "Manga")
    (app / "Manga").chmod(0o755)
    shutil.copyfile(ROOT / "assets/manga.png", app / "Manga.png")
    install = (ROOT / "scripts/install_linux.sh").read_text(encoding="utf8")
    (app / "instalar.sh").write_text(install.replace("@VERSION@", VERSION), encoding="utf8")
    (app / "instalar.sh").chmod(0o755)
    shutil.copyfile(ROOT / "docs/pt-BR/linux.md", app / "LEIA-ME.txt")
    docs = app / "docs/pt-BR"
    docs.mkdir(parents=True)
    shutil.copyfile(ROOT / "docs/quickstart.txt", app / "docs/quickstart.txt")
    for guide in ("local-privacy.md", "network-privacy.md"):
        shutil.copyfile(ROOT / "docs" / guide, app / "docs" / guide)
    for page in ["linux.md", "metricas.md"]:
        shutil.copyfile(ROOT / "docs/pt-BR" / page, docs / page)
    licenses = app / "licencas"
    licenses.mkdir()
    shutil.copyfile(ROOT / "LICENSE", licenses / "dTalk-MIT.txt")
    shutil.copyfile(ROOT / "NOTICE.md", licenses / "NOTICE.md")
    for path in (ROOT / "licenses").glob("*.txt"):
        shutil.copyfile(path, licenses / path.name)
    for name, content in voice_model.packaged_files().items():
        (app / name).write_bytes(content)
    (licenses / "dependencias.txt").write_text(rust_notices(TARGET), encoding="utf8")
    std = Path(command("rustc", "--print", "sysroot")) / "share/doc/rust"
    (licenses / "Rust/licenses").mkdir(parents=True)
    shutil.copyfile(std / "COPYRIGHT-library.html", licenses / "Rust/COPYRIGHT-library.html")
    for path in (std / "licenses").glob("*.txt"):
        shutil.copyfile(path, licenses / "Rust/licenses" / path.name)


def package(binary: Path, output: Path):
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output) as tmp:
        app = Path(tmp) / NAME
        stage(binary, app)
        archive = Path(tmp) / f"{NAME}.tar.gz"
        # A second packaging run on the same build should produce the same digest.
        timestamp = int(os.environ.get("SOURCE_DATE_EPOCH", int(binary.stat().st_mtime)))
        with (
            archive.open("wb") as raw,
            gzip.GzipFile(filename="", fileobj=raw, mode="wb", compresslevel=6, mtime=timestamp) as compressed,
            # The native updater accepts regular USTAR files only.
            tarfile.open(fileobj=compressed, mode="w", format=tarfile.USTAR_FORMAT) as bundle,
        ):
            for path in sorted(app.rglob("*")):
                if path.is_file():
                    member = bundle.gettarinfo(str(path), arcname=str(path.relative_to(app.parent)))
                    member.uid = member.gid = 0
                    member.uname = member.gname = ""
                    member.mtime = timestamp
                    member.mode = 0o755 if path.name in {"Manga", "instalar.sh"} else 0o644
                    with path.open("rb") as stream:
                        bundle.addfile(member, stream)
        with archive.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        # Build the archive from a clean staging area, never from a previously run copy.
        dest = output / NAME
        if dest.is_symlink():
            raise ValueError(f"Refusing to follow a symbolic link at {dest}")
        dest.mkdir(exist_ok=True)
        for path in sorted(app.rglob("*")):
            target = dest / path.relative_to(app)
            if target.is_symlink():
                raise ValueError(f"Refusing to follow a symbolic link in {dest}")
            if path.is_dir():
                target.mkdir(exist_ok=True)
            else:
                path.replace(target)
        archive.replace(output / archive.name)
        checksum = Path(tmp) / f"{archive.name}.sha256"
        checksum.write_text(f"{digest}  {archive.name}\n", encoding="ascii")
        checksum.replace(output / checksum.name)
        print(f"Run {dest / 'Manga'}")
        print(f"Archive {output / archive.name}")
        print(f"SHA-256 {digest}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--output", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    package(args.binary, args.output)

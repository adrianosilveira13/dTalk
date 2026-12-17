#!/usr/bin/env python3
"""Package the relay binaries, instructions and license notices."""
import argparse
from pathlib import Path
import re
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile

from notices import ROOT, command, rust_notices
from package_client import VERSION, check_zip

PACKAGE = f"dTalk-Relay-Draft-1-v{VERSION}-x64.zip"
TARGETS = {
    "Windows-x64": ("x86_64-pc-windows-gnu", "room-relay.exe"),
    "Linux-x64": ("x86_64-unknown-linux-musl", "room-relay"),
}


def files():
    # Use the fixed build tree, never an operator's installation or state.
    yield "LICENSE", ROOT / "LICENSE"
    yield "README.md", ROOT / "mesh/relay/README.md"
    yield "LEIA-ME.md", ROOT / "docs/pt-BR/relay.md"
    yield "licenses/Protocolo.txt", ROOT / "licenses/Protocolo.txt"
    yield "licenses/LICENSE-musl.txt", ROOT / "mesh/relay/LICENSE-musl.txt"
    for folder, (triple, name) in TARGETS.items():
        yield folder + "/" + name, ROOT / "target" / triple / "release" / name
        notices = rust_notices(triple, "mesh/relay/Cargo.toml", "Room Relay")
        yield f"licenses/{folder}.txt", notices.encode("utf-8")
    std = Path(command("rustc", "--print", "sysroot")) / "share/doc/rust"
    yield "licenses/Rust/COPYRIGHT-library.html", std / "COPYRIGHT-library.html"
    for path in sorted((std / "licenses").glob("*.txt")):
        yield f"licenses/Rust/licenses/{path.name}", path


def verify(package: Path):
    check_zip(package)
    expected = []
    with ZipFile(package) as archive:
        for name, source in files():
            relative = "Room-Relay/" + name
            expected.append(relative)
            data = archive.read(relative)
            if data != (source.read_bytes() if isinstance(source, Path) else source):
                raise ValueError(f"Unexpected contents in {name}. Rebuild the relay package.")
            if name.startswith("Windows-x64/"):
                offset = int.from_bytes(data[60:64], "little")
                if data[:2] != b"MZ" or data[offset:offset+6] != b"PE\0\0\x64\x86":
                    raise ValueError("Invalid Windows x64 binary.")
            if name.startswith("Linux-x64/"):
                if data[:6] != b"\x7fELF\x02\x01" or data[18:20] != b"\x3e\0":
                    raise ValueError("Invalid Linux x86-64 binary.")
            if re.search(rb"P2PN1-[A-Za-z0-9_-]{256,}", data):
                raise ValueError(f"Possible network credential in {name}.")
        if sorted(archive.namelist()) != sorted(expected):
            raise ValueError("Unexpected content in the relay package.")


def build(destination: Path) -> Path:
    destination.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination) as temp:
        package = Path(temp) / PACKAGE
        with ZipFile(package, "w", compression=ZIP_DEFLATED, compresslevel=6) as archive:
            for name, item in files():
                if isinstance(item, Path):
                    if item.is_symlink():
                        raise ValueError(f"Symlinks are disallowed in {name}.")
                    archive.write(item, "Room-Relay/" + name)
                else:
                    archive.writestr("Room-Relay/" + name, item)
        verify(package)
        return package.replace(destination / PACKAGE)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", "--destino", type=Path, default=ROOT / "dist")
    print(build(parser.parse_args().output).name)

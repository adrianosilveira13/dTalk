#!/usr/bin/env python3
"""Build the portable Rust workspace and interoperability kit without the desktop."""

from pathlib import Path
import subprocess
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile

from package_client import ROOT, VERSION, check_zip, rust_sources

NAME = f"dTalk-Draft-2-v{VERSION}"
MANIFEST = """[workspace]
members = ["mesh", "protocol"]
resolver = "3"

[profile.dev]
debug = 0

[profile.dev.package."*"]
opt-level = 2
"""


def sdk_zip(destination: Path) -> Path:
    destination.mkdir(parents=True, exist_ok=True)
    output = destination / (NAME + ".zip")
    extras = {
        "Cargo.lock", "LICENSE", ".gitattributes", ".gitignore", "licenses/Protocolo.txt",
        "scripts/protocol_schema.py", "scripts/test_protocol_schema.py", "docs/network-privacy.md",
    }
    with tempfile.TemporaryDirectory(prefix="peer-rooms-") as temporary:
        root = Path(temporary) / NAME
        for item in rust_sources():
            name = item.relative_to(ROOT).as_posix()
            if name in extras or name.startswith(("mesh/", "protocol/", "docs/protocol/",
                                                  "examples/python/", "tests/network-lab/")):
                target = root / name
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(item.read_bytes())
        (root / "Cargo.toml").write_text(MANIFEST, encoding="utf-8", newline="\n")
        readme = (root / "mesh/README.md").read_text(encoding="utf-8")
        (root / "README.md").write_text(
            readme.replace("](../", "](").replace("examples/quickstart.rs", "mesh/examples/quickstart.rs"),
            encoding="utf-8", newline="\n",
        )
        # Cargo removes only the unused applications from the existing lock.
        subprocess.run(["cargo", "tree", "--workspace", "--offline", "--depth", "0"],
                       cwd=root, check=True, stdout=subprocess.DEVNULL)
        if 'name = "moxim"' in (root / "Cargo.lock").read_text(encoding="utf8"):
            raise ValueError("Unexpected desktop dependency")
        with ZipFile(output, "w", compression=ZIP_DEFLATED, compresslevel=6) as archive:
            for f in sorted(root.rglob("*")):
                if f.is_file() and "target" not in f.relative_to(root).parts:
                    archive.write(f, f.relative_to(root.parent).as_posix())
    check_zip(output)
    return output


if __name__ == "__main__":
    print(sdk_zip(ROOT / "dist").name)

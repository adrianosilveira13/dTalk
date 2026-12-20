#!/usr/bin/env python3
"""Collect the original dependency notices without downloading files."""
from __future__ import annotations

import json
from pathlib import Path
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]

# These releases do not ship a standalone license at the crate root.
# Pin the exact crate version and repository so a future update gets reviewed.
ARCHIVED_MIT = {
    ("dispatch 0.2.0", "http://github.com/SSheldon/rust-dispatch"): "LICENSE-dispatch.txt",
    # src/lib.rs, lines 1–19, d12513f1e3768a7f2a2e1b4d650139eb92a4ae9b
    ("bech32 0.9.1", "https://github.com/rust-bitcoin/rust-bech32"): "LICENSE-bech32.txt",
    # LICENSES/MIT.txt, d36b805dbd7dd65f2df947235c5bcc573afe2c76
    ("cookie-factory 0.3.3", "https://github.com/rust-bakery/cookie-factory"): "LICENSE-cookie-factory.txt",
}


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True, encoding="utf-8").strip()


def rust_notices(target: str, manifest: str = "Cargo.toml", product: str = "Manga") -> str:
    metadata = json.loads(command(
        "cargo", "metadata", "--locked", "--offline", "--format-version", "1",
        "--filter-platform", target, "--manifest-path", manifest,
    ))
    items = {}
    for item in metadata["packages"]:
        if not item["source"]:
            continue
        root = Path(item["manifest_path"]).parent
        name = f'{item["name"]} {item["version"]}'
        texts = [
            p for p in root.iterdir() if p.is_file() and
            p.name.lower().startswith(("license", "licence", "copying", "notice", "unlicense", "copyright"))
        ]
        if item["name"] == "epaint_default_fonts":
            texts.extend((root / "fonts").glob("*.txt"))
        archived = ARCHIVED_MIT.get((name, item["repository"]))
        # The macOS crates share a workspace license outside their crate folders.
        if item["repository"] == "https://github.com/madsmtm/objc2" and item["license"] == "MIT":
            archived = "LICENSE-objc2.txt"
        if not texts and archived and item["license"] == "MIT":
            texts.append(ROOT / "licenses/rust" / archived)
        if (not texts and item["repository"] == "https://github.com/MOZGIII/rustls-cert-utils"
                and item["license"] == "MIT"):
            # Upstream LICENSE at ec665449965537eebedb540b4571a042b651d811.
            texts.append(ROOT / "mesh/relay/LICENSE-rustls-cert-utils.txt")
        items[name] = (item, texts)
    licenses = {}
    rustdoc = Path(command("rustc", "--print", "sysroot")) / "share/doc/rust/licenses"
    default = {"Apache-2.0": rustdoc / "Apache-2.0.txt"}
    boost = next((p for name, (_, files) in items.items() if name.startswith("error-code ")
                  for p in files if p.name == "LICENSE"), None)
    if boost:
        default["BSL-1.0"] = boost
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf8"))["workspace"]["package"]["version"]
    docs = [f"{product} {version} • Rust dependencies", command("rustc", "--version"), target, ""]
    for name, (item, files) in sorted(items.items()):
        # The aec3 archive omits the shared workspace LICENSE. Both crates
        # were published from Sonora 1632d47c1e77d0857f9145bd175134b348541e11.
        if (name == "sonora-aec3 0.3.0" and not files
                and item["repository"] == "https://github.com/dignifiedquire/sonora"
                and item["license"] == "BSD-3-Clause"):
            parent, _ = items["sonora 0.3.0"]
            files.append(Path(parent["manifest_path"]).parent / "LICENSE")
        if not any(p.name.lower().startswith(("license", "licence", "copying", "unlicense")) for p in files):
            key = next((k for k in default if k in item["license"]), None)
            if key is None:
                raise RuntimeError(f"Review the license notices for {name}")
            files.append(default[key])
        numbers = []
        for path in sorted(files, key=lambda p: p.name):
            content = path.read_text(encoding="utf-8", errors="replace").strip()
            idx = licenses.setdefault(content, len(licenses) + 1)
            numbers.append(str(idx))
        docs.extend([name, item["license"], item["repository"] or
                     "https://crates.io/crates/"+item["name"]])
        if item["name"].startswith("symphonia") and item["license"] == "MPL-2.0":
            docs.append(f"Source https://crates.io/api/v1/crates/{item['name']}/{item['version']}/download")
        docs.extend(["Notices " + ", ".join(numbers), ""])
    for text, number in licenses.items():
        docs.extend([f"========== {number} ==========", text, ""])
    return "\n".join(docs)


if __name__ == "__main__":
    print(rust_notices("x86_64-pc-windows-gnu"))

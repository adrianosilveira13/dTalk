#!/usr/bin/env python3
"""Prepare, sign and verify desktop updates for Windows, Linux and macOS."""
from __future__ import annotations

import argparse
import getpass
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tarfile
import tempfile
import time
import tomllib

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey

ROOT = Path(__file__).resolve().parents[1]
CHANNEL = ROOT / "installer/update-channel.json"
DIST = ROOT / "dist"
MANIFEST = "windows-x64.json"
LINUX_MANIFEST = "linux-x64.json"
WINDOWS = "windows-x86_64"
LINUX = "linux-x86_64"
MACOS = "macos-aarch64"
MACOS_MANIFEST = "macos-arm64.json"
DOMAIN = b"dTalk desktop update v1\0"
LIMIT = 256 * 1024 * 1024
LIFETIME = 90 * 86400
PROJECT = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
VERSION = PROJECT["workspace"]["package"]["version"]


def require(condition, message):
    if not condition:
        raise ValueError(message)


def version_tuple(version):
    require(re.fullmatch(r"(?:0|[1-9][0-9]{0,4})(?:\.(?:0|[1-9][0-9]{0,4})){2}", version),
            "Use a numeric major.minor.patch version")
    parts = tuple(map(int, version.split(".")))
    require(max(parts) <= 65535, "A Windows version field exceeds 65535")
    return parts


def check_channel(config):
    require(set(config) == {"repository", "product", "public_key"}, "Unexpected channel fields")
    token = r"[A-Za-z0-9][A-Za-z0-9_.-]{0,99}"
    require(re.fullmatch(token, config["product"]), "Invalid product identifier")
    require(re.fullmatch(f"{token}/{token}", config["repository"]), "Invalid repository")
    require(re.fullmatch(r"[a-f0-9]{64}", config["public_key"] or ""), "Set the channel public key before building")


def private_location(path):
    path = Path(path).expanduser().absolute()
    target = path.resolve()
    require(not path.is_relative_to(ROOT) and not target.is_relative_to(ROOT),
            "Store the private key outside the checkout")
    return target


def generate(path, passphrase):
    require(len(passphrase) >= 12, "Choose a passphrase of at least 12 characters")
    target = private_location(path)
    target.parent.mkdir(exist_ok=True, mode=0o700, parents=True)
    key = Ed25519PrivateKey.generate()
    data = key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8,
                             serialization.BestAvailableEncryption(passphrase))
    with os.fdopen(os.open(target, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as out:
        out.write(data)
    return key.public_key().public_bytes_raw().hex()


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def record(config, version, installer, issued, *, target=WINDOWS):
    check_channel(config)
    version_tuple(version)
    require(installer.is_file() and not installer.is_symlink(), "Use a regular installer file")
    size = installer.stat().st_size
    require(0 < size <= LIMIT, "Installer outside the permitted size range")
    with installer.open("rb") as stream:
        if target == LINUX:
            require(installer.name == f"Manga-Linux-{version}-x86_64.tar.gz"
                    and stream.read(3) == b"\x1f\x8b\x08", "Expected the Linux x86-64 archive")
        elif target == MACOS:
            require(installer.name == f"Manga-macOS-{version}-arm64.zip"
                    and stream.read(4) == b"PK\x03\x04", "Expected the macOS Apple Silicon archive")
        else:
            require(target == WINDOWS and stream.read(2) == b"MZ", "Expected a Windows installer")
    return {"schema": 1, "product": config["product"], "repository": config["repository"],
            "channel": "stable", "target": target, "version": version,
            "published": issued, "expires": issued + LIFETIME, "size": size, "sha256": digest(installer)}


def sign(config, version, installer, key, issued, *, target=WINDOWS):
    release = record(config, version, installer, issued, target=target)
    public = key.public_key().public_bytes_raw().hex()
    require(public == config["public_key"], "The private key does not match the embedded channel")
    signed = json.dumps(release, sort_keys=True, separators=(",", ":"))
    signature = key.sign(DOMAIN + signed.encode()).hex()
    return (json.dumps({"signed": signed, "signature": signature}, indent=2) + "\n").encode()


def verify(config, version, installer, manifest, now, *, target=WINDOWS):
    check_channel(config)
    require(len(manifest) <= 16 * 1024, "Oversized update metadata")
    env = json.loads(manifest.decode("utf-8"), object_pairs_hook=unique_fields)
    require(set(env) == {"signed", "signature"}, "Incorrect envelope")
    require(re.fullmatch("[0-9a-f]{128}", env["signature"]), "Malformed signature")
    pub = Ed25519PublicKey.from_public_bytes(bytes.fromhex(config["public_key"]))
    pub.verify(bytes.fromhex(env["signature"]), DOMAIN + env["signed"].encode())
    release = json.loads(env["signed"], object_pairs_hook=unique_fields)
    issued = release["published"]
    require(type(issued) is int and 0 < issued <= now + 300, "Invalid publication time")
    require(release == record(config, version, installer, issued, target=target),
            "Installer or channel does not match")
    require(now < release["expires"], "Expired manifest")
    return release


def unique_fields(pairs):
    fields = dict(pairs)
    require(len(fields) == len(pairs), "Duplicate JSON field")
    return fields


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()


def revision():
    require(not git("status", "--porcelain"), "Use a clean checkout for distribution builds")
    return git("rev-parse", "HEAD")


def setup_name(version):
    version_tuple(version)
    return f"Manga-Setup-{version}-x64.exe"


def prepare(config, key_path, ffmpeg, *, linux=False, read_password=getpass.getpass):
    check_channel(config)
    head = revision()
    ffmpeg = ffmpeg.resolve(strict=True)
    require(ffmpeg.is_file(), "Point --ffmpeg to ffmpeg.exe in its original distribution")
    key_path = private_location(key_path)
    require(key_path.is_file(), "The signing key is missing")
    for cmd in [
        [sys.executable, "scripts/test_release.py"],
        ["bash", "scripts/build.sh"],
        ["bash", "scripts/build_guide.sh"],
        [sys.executable, "scripts/package_client.py", str(ffmpeg)],
        [sys.executable, "scripts/installer.py"],
    ]:
        subprocess.run(cmd, cwd=ROOT, check=True)
    if linux:
        subprocess.run(["bash", "scripts/build_linux.sh"], cwd=ROOT, check=True)
    require(revision() == head, "Source changed while building")
    prompt = read_password("Release key passphrase: ").encode()
    key = serialization.load_pem_private_key(key_path.read_bytes(), password=prompt)
    require(isinstance(key, Ed25519PrivateKey), "Expected an Ed25519 key")
    prepare_manifests(config, key, head, linux=linux)
    print(f"Prepared {'Windows and Linux' if linux else 'Windows'} {VERSION} at {head}. No upload was made.")


def prepare_manifests(config, key, head, *, linux=False):
    """Build the platform-specific envelopes only after all packages are ready."""
    installer = DIST / setup_name(VERSION)
    stamp = int(time.time())
    data = sign(config, VERSION, installer, key, stamp)
    verify(config, VERSION, installer, data, stamp)
    if linux:
        archive, _, _ = linux_assets(DIST)
        linux_data = sign(config, VERSION, archive, key, stamp, target=LINUX)
        verify(config, VERSION, archive, linux_data, stamp, target=LINUX)
    require(revision() == head, "Source changed while signing")
    if linux:
        (DIST / LINUX_MANIFEST).write_bytes(linux_data)
    (DIST / MANIFEST).write_bytes(data)
    (DIST / "release-commit.txt").write_text(head + "\n", encoding="ascii")


def linux_assets(folder):
    """Check the package emitted by build_linux.sh before and after upload."""
    root = f"Manga-Linux-{VERSION}-x86_64"
    archive = folder / f"{root}.tar.gz"
    checksum = folder / f"{archive.name}.sha256"
    for path in (archive, checksum):
        require(path.is_file() and not path.is_symlink(), f"Missing Linux release file {path.name}")
    sha = digest(archive)
    require(checksum.read_bytes() == f"{sha}  {archive.name}\n".encode("ascii"),
            "Linux checksum does not match the archive")
    names = set()
    with tarfile.open(archive, "r:gz") as bundle:
        for item in bundle:
            parts = PurePosixPath(item.name).parts
            require(item.isfile() and not item.pax_headers and len(parts) >= 2
                    and parts[0] == root and ".." not in parts
                    and str(PurePosixPath(item.name)) == item.name and "\\" not in item.name
                    and item.name not in names, "Unexpected Linux archive entry")
            names.add(item.name)
            if item.name == f"{root}/Manga":
                header = bundle.extractfile(item).read(20)
                require(item.mode & 0o111 and header.startswith(b"\x7fELF\x02\x01")
                        and header[18:] == b"\x3e\x00", "Expected an executable for Linux x86-64")
    require(all(f"{root}/{item}" in names for item in
                ("Manga", "Manga.png", "instalar.sh", "LEIA-ME.txt", "dfn3_ll.nnef.tar",
                 "licencas/dependencias.txt", "docs/quickstart.txt")),
            "Incomplete Linux package")
    return archive, checksum, sha


def signed_linux_assets(folder, config):
    archive, checksum, sha = linux_assets(folder)
    manifest = folder / LINUX_MANIFEST
    require(manifest.is_file() and not manifest.is_symlink(), "Missing Linux update manifest")
    verify(config, VERSION, archive, manifest.read_bytes(), int(time.time()), target=LINUX)
    return archive, checksum, sha, manifest


def portable_asset(folder, build_root=ROOT):
    """Use the installer allowlist and check the portable EXE against the local build."""
    from installer import unpack
    from package_client import PORTABLE
    path = folder / PORTABLE
    require(path.is_file() and not path.is_symlink(), f"Missing portable release file {path.name}")
    with tempfile.TemporaryDirectory(prefix="manga-portable-") as staging:
        stage = Path(staging)
        unpack(path, stage)
        exe = digest(stage / "Manga.exe")
        targets = ("x86_64-pc-windows-gnu", "x86_64-pc-windows-msvc")
        builds = [build_root / "target" / target / "release/moxim.exe" for target in targets]
        require(any(app.is_file() and not app.is_symlink() and digest(app) == exe for app in builds),
                "The portable version differs from the Windows build")
        require(digest(stage / "GuiaManga.exe") == digest(folder / "GuiaManga.exe"),
                "The portable guide differs from the local build")
    return path


def compare_zip_contents(candidate: Path, reference: Path):
    """The ZIP timestamp can vary. Require identical entries with no extra files."""
    from zipfile import ZipFile
    with ZipFile(candidate) as actual, ZipFile(reference) as expected:
        names = sorted(expected.namelist())
        require(sorted(actual.namelist()) == names and len(names) == len(set(names)),
                f"{candidate.name} has unexpected entries")
        for name in names:
            require(actual.getinfo(name).file_size == expected.getinfo(name).file_size
                    and actual.read(name) == expected.read(name),
                    f"{candidate.name} differs from this revision at {name}")


def developer_assets(folder: Path) -> list[Path]:
    from package_client import source_zip
    from package_relay import PACKAGE, verify as verify_relay
    from sdk import sdk_zip
    paths = []
    with tempfile.TemporaryDirectory(prefix="manga-sources-") as temp:
        for generator in (source_zip, sdk_zip):
            fresh = generator(Path(temp))
            asset = folder / fresh.name
            require(asset.is_file() and not asset.is_symlink(), f"Missing {asset.name}")
            compare_zip_contents(asset, fresh)
            paths.append(asset)
    relay = folder / PACKAGE
    require(relay.is_file() and not relay.is_symlink(), "Missing the optional relay ZIP")
    verify_relay(relay)
    return [*paths, relay]


def publish(config, cli, notes, ffmpeg_source=None, *, linux=False, portable=False, developer_tools=False):
    """Publish only after checking the exact local assets and the server's draft copies."""
    check_channel(config)
    head = revision()
    require((DIST / "release-commit.txt").read_text().strip() == head, "Prepare this revision first")
    installer = DIST / setup_name(VERSION)
    signed = DIST / MANIFEST
    release = verify(config, VERSION, installer, signed.read_bytes(), int(time.time()))
    repo = config["repository"]
    version_tag = f"v{VERSION}"
    source = PROJECT["package"]["repository"]
    require(re.fullmatch(r"https://github.com/[\w.-]+/[\w.-]+", source), "Invalid source repository")
    require(notes.strip(), "Write release notes in English")

    def gh(*args):
        return subprocess.check_output([cli, *args], text=True, cwd=ROOT).strip()

    account = gh("api", "user", "--jq", ".login")
    require(account == repo.split("/")[0], "Sign in as the release repository owner")
    published_head = gh("api", "repos/" + source.removeprefix("https://github.com/") +
                        "/commits/main", "--jq", ".sha")
    require(published_head == head, "Publish the reviewed source on main first")
    prior = gh("api", f"repos/{repo}/releases?per_page=100", "--paginate", "--jq",
               ".[] | {tag_name, draft, prerelease} | @json")
    for line in prior.splitlines():
        r = json.loads(line)
        require(r["tag_name"] != version_tag, "A release or draft already exists")
        if not r["draft"] and not r["prerelease"]:
            require(version_tuple(r["tag_name"].removeprefix("v")) < version_tuple(VERSION),
                    "Refusing to publish an older release")
    platforms = "Windows 11 x64 and Linux x86-64" if linux else "Windows 11 x64"
    title = "Windows and Linux" if linux else "Windows"
    body = (f"{notes.strip()}\n\n[Source code]({source}/tree/{head}) · {platforms}\n\n"
            f"SHA-256 of `{installer.name}`\n\n`{release['sha256']}`\n")
    # Both URLs must remain available for clients that skip the rename release.
    legacy = DIST / f"Moxim-Setup-{VERSION}-x64.exe"
    require(legacy.is_file() and not legacy.is_symlink() and digest(legacy) == release["sha256"],
            "The Moxim compatibility installer must be identical to the Manga installer")
    assets = [installer, legacy, signed]
    if linux:
        archive, checksum, linux_digest, linux_manifest = signed_linux_assets(DIST, config)
        assets.extend((archive, checksum, linux_manifest))
        body += f"\nSHA-256 of `{archive.name}`\n\n`{linux_digest}`\n"
    if ffmpeg_source is not None:
        require(ffmpeg_source.is_file() and not ffmpeg_source.is_symlink()
                and re.fullmatch(r"FFmpeg-[0-9]+(?:\.[0-9]+){1,2}-source\.zip", ffmpeg_source.name),
                "Expected a corresponding FFmpeg-X.Y[.Z]-source.zip archive")
        source_digest = digest(ffmpeg_source)
        body += f"\nSHA-256 of `{ffmpeg_source.name}`\n\n`{source_digest}`\n"
        assets.append(ffmpeg_source.resolve())
    if portable:
        assets.append(portable_asset(DIST))
    if developer_tools:
        assets.extend(developer_assets(DIST))
    expected = {asset.name: digest(asset) for asset in assets}
    checks = DIST / f"Manga-{VERSION}-SHA256SUMS.txt"
    require(not checks.is_symlink(), "Refusing to overwrite a checksum symlink")
    checks.write_bytes("".join(f"{sha}  {name}\n" for name, sha in expected.items()).encode("ascii"))
    expected[checks.name] = digest(checks)
    assets.append(checks)
    gh("release", "create", version_tag, *map(str, assets), "--repo", repo, "--draft",
       "--title", f"Manga {VERSION} for {title}", "--notes", body)
    with tempfile.TemporaryDirectory(prefix="dtalk-verify-") as folder:
        gh("release", "download", version_tag, "--repo", repo, "--dir", folder,
           *(arg for asset in assets for arg in ("--pattern", asset.name)))
        for name, sha in expected.items():
            require(digest(Path(folder) / name) == sha, f"The draft asset changed: {name}")
        downloaded = (Path(folder) / MANIFEST).read_bytes()
        require(downloaded == signed.read_bytes(), "The draft manifest changed")
        for asset in (installer, legacy):
            verify(config, VERSION, Path(folder) / asset.name, downloaded, int(time.time()))
        if linux:
            require(signed_linux_assets(Path(folder), config)[2] == linux_digest,
                    "The draft Linux archive changed")
        if ffmpeg_source is not None:
            require(digest(Path(folder) / ffmpeg_source.name) == source_digest,
                    "The draft FFmpeg source archive changed")
    print(gh("release", "edit", version_tag, "--repo", repo, "--draft=false", "--latest"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    keygen = actions.add_parser("keygen", help="Create an encrypted offline key outside this checkout")
    keygen.add_argument("--key", required=True, type=Path)
    local = actions.add_parser("prepare", help="Test, build and sign locally")
    local.add_argument("--key", required=True, type=Path)
    local.add_argument("--ffmpeg", required=True, type=Path)
    local.add_argument("--linux", action="store_true", help="Also build and sign the Linux archive")
    check = actions.add_parser("verify", help="Verify the local installer and manifest")
    check.add_argument("--linux", action="store_true", help="Also verify Linux archive, checksum and signature")
    upload = actions.add_parser("publish", help="Upload, re-download, verify and publish a signed build")
    upload.add_argument("--gh", default="gh", help="GitHub CLI or an account-specific wrapper")
    upload.add_argument("--notes", required=True, type=Path, help="English release notes in Markdown")
    upload.add_argument("--ffmpeg-source", type=Path, help="Also upload and verify the matching FFmpeg source ZIP")
    upload.add_argument("--linux", action="store_true", help="Include the signed Linux update and checksum")
    upload.add_argument("--portable", action="store_true", help="Include the checked Windows portable ZIP")
    upload.add_argument("--developer-tools", action="store_true",
                        help="Include matching source, protocol SDK and private relay packages")
    args = parser.parse_args()
    config = json.loads(CHANNEL.read_bytes(), object_pairs_hook=unique_fields)
    if args.action == "keygen":
        secret = getpass.getpass("New private key passphrase: ")
        require(secret == getpass.getpass("Repeat passphrase: "), "Passphrases differ")
        print("Public verification key for installer/update-channel.json")
        print(generate(args.key, secret.encode()))
    elif args.action == "prepare":
        prepare(config, args.key, args.ffmpeg, linux=args.linux)
    elif args.action == "verify":
        verify(config, VERSION, DIST / setup_name(VERSION), (DIST / MANIFEST).read_bytes(), int(time.time()))
        print(f"Verified Windows {VERSION}")
        if args.linux:
            signed_linux_assets(DIST, config)
            print(f"Verified Linux {VERSION}")
    else:
        publish(config, args.gh, args.notes.read_text(encoding="utf-8"), args.ffmpeg_source,
                linux=args.linux, portable=args.portable, developer_tools=args.developer_tools)


if __name__ == "__main__":
    main()

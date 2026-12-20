#!/usr/bin/env python3
"""Transfer only public hashes and signatures between the build and signing PCs."""
import argparse
import getpass
import json
from pathlib import Path
import re
import sys
import time
from zipfile import ZIP_DEFLATED, ZipFile

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

import release as r

ASSETS = {
    r.MANIFEST: (r.WINDOWS, r.setup_name(r.VERSION)),
    r.LINUX_MANIFEST: (r.LINUX, f"Manga-Linux-{r.VERSION}-x86_64.tar.gz"),
    r.MACOS_MANIFEST: (r.MACOS, f"Manga-macOS-{r.VERSION}-arm64.zip"),
}
SIGNED = f"Manga-{r.VERSION}-indices.zip"


def identities(config, directory):
    result = {}
    for index, (target, name) in ASSETS.items():
        record = r.record(config, r.VERSION, directory / name, 0, target=target)
        result[index] = {k: record[k] for k in ("size", "sha256")}
    return result


def kit(config, directory, output):
    records = identities(config, directory)
    with ZipFile(output, "x", compression=ZIP_DEFLATED) as archive:
        for name in ("Cargo.toml", "installer/update-channel.json",
                     "scripts/release.py", "scripts/sign_desktop.py"):
            archive.write(r.ROOT / name, name)
        archive.writestr("hashes.json", json.dumps(records, indent=2))
        archive.writestr("assinar.cmd",
            '@echo off\r\ncd /d "%~dp0"\r\npy -3 scripts\\sign_desktop.py sign\r\npause\r\n')
        archive.writestr("LEIA-ME.txt", f"""Manga {r.VERSION} — assinatura local
Extraia todo o ZIP no computador que já tem a chave.
Use Python 3.11 ou mais recente com cryptography 41 ou mais recente.
No Windows, abra assinar.cmd. Se faltar a biblioteca, use py -3 -m pip install cryptography.
No Mac ou Linux, execute python3 scripts/sign_desktop.py sign em um terminal.
Confira os três SHA-256 com os da compilação antes de assinar.
Indique o caminho do arquivo PEM original e digite a senha só no terminal local.
Devolva somente {SIGNED}. O programa não envia dados pela rede.
""")


def sign(config, records, key, stamp, output):
    r.check_channel(config)
    r.require(isinstance(key, Ed25519PrivateKey), "Expected an Ed25519 key")
    r.require(key.public_key().public_bytes_raw().hex() == config["public_key"],
              "Esta chave não corresponde ao canal de atualização do Manga.")
    r.require(set(records) == set(ASSETS), "Unexpected platforms")
    files = {}
    for index, (target, _) in ASSETS.items():
        size, digest = records[index]["size"], records[index]["sha256"]
        r.require(type(size) is int and 0 < size <= r.LIMIT and
                  re.fullmatch("[0-9a-f]{64}", digest), "Invalid size or digest")
        record = dict(schema=1, product=config["product"], repository=config["repository"],
                      channel="stable", target=target, version=r.VERSION, published=stamp,
                      expires=stamp + r.LIFETIME, size=size, sha256=digest)
        signed = json.dumps(record, sort_keys=True, separators=(",", ":"))
        signature = key.sign(r.DOMAIN + signed.encode()).hex()
        files[index] = json.dumps(dict(signed=signed, signature=signature), indent=2) + "\n"
    with ZipFile(output, "x", compression=ZIP_DEFLATED) as archive:
        for name, data in files.items():
            archive.writestr(name, data)


def verify(config, directory, source):
    with ZipFile(source) as archive:
        r.require(sorted(archive.namelist()) == sorted(ASSETS), "Expected three indices")
        data = {}
        for index, (target, name) in ASSETS.items():
            r.require(archive.getinfo(index).file_size <= 16384, "Oversized metadata")
            data[index] = archive.read(index)
            r.verify(config, r.VERSION, directory / name, data[index], int(time.time()), target=target)
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("kit", "sign", "verify"))
    parser.add_argument("--assets", type=Path, default=r.DIST)
    parser.add_argument("--zip", type=Path)
    args = parser.parse_args()
    config = json.loads(r.CHANNEL.read_bytes())
    if args.action == "kit":
        kit(config, args.assets, args.zip or Path(f"Manga-{r.VERSION}-Assinar.zip"))
    elif args.action == "verify":
        for index, content in verify(config, args.assets, args.zip or Path(SIGNED)).items():
            (args.assets / index).write_bytes(content)
            print(index, "OK")
    else:
        r.require(sys.stdin.isatty(), "Use um terminal local.")
        records = json.loads((r.ROOT / "hashes.json").read_bytes(), object_pairs_hook=r.unique_fields)
        print(config["repository"], r.VERSION, config["public_key"])
        for index, (_, name) in ASSETS.items():
            print(name, records[index]["size"], records[index]["sha256"])
        print("Confira os hashes antes de continuar.")
        path = r.private_location(input("Caminho do PEM original: ").strip().strip('"'))
        key = serialization.load_pem_private_key(
            path.read_bytes(), password=getpass.getpass("Senha local: ").encode())
        sign(config, records, key, int(time.time()), r.ROOT / SIGNED)
        print("Assinado. Devolva somente", SIGNED)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as error:
        raise SystemExit(str(error))

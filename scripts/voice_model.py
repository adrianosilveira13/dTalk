"""Fetch the pinned voice model explicitly. Packaging and Manga itself work offline."""
import argparse
import hashlib
import io
from pathlib import Path
import tarfile
import urllib.request

VERSION = "0.11.11"
NAME = "dfn3_ll.nnef.tar"
ARCHIVE = f"sew-dfn3-{VERSION}.tar.gz"
URL = f"https://github.com/Alakazam-211/sew-releases/releases/download/v{VERSION}/{ARCHIVE}"
ARCHIVE_SIZE = 36_353_582
ARCHIVE_HASH = "153721fd5f9f33663da7d831b3b611adcb9ca9e65233a6128d94941ad48d6697"
MODEL_HASH = "b6e52c0bc66b82e42e3403d22cdd3b847143026d6a41cc4380a97b044f7766af"
CACHE = Path(__file__).resolve().parents[1] / "target" / "voice" / ARCHIVE
NOTICE = "licencas/DeepFilterNet3.txt"


def check_weights(model: bytes):
    if hashlib.sha256(model).hexdigest() != MODEL_HASH:
        raise ValueError("Unexpected weights for DeepFilterNet3")


def unpack(data: bytes):
    # Verify the complete upstream artifact (including its notices) before
    # parsing it. Read only named regular files, never extract paths.
    if len(data) != ARCHIVE_SIZE or hashlib.sha256(data).hexdigest() != ARCHIVE_HASH:
        raise ValueError("Unexpected DeepFilterNet3 archive")
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        def read(name):
            entry = archive.getmember("dfn3/" + name)
            if not entry.isfile():
                raise ValueError("Expected a regular file")
            with archive.extractfile(entry) as member:
                return member.read()

        model = read(NAME)
        check_weights(model)
        texts = [read(name) for name in ("NOTICE", "LICENSE-MIT", "LICENSE-APACHE")]
        return model, b"\n\n".join(texts)


def packaged_files():
    if not CACHE.is_file():
        raise ValueError("Run python scripts/voice_model.py before packaging the client.")
    with CACHE.open("rb") as stream:
        model, notices = unpack(stream.read(ARCHIVE_SIZE + 1))
    return {NAME: model, NOTICE: notices}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, help="Use a local copy of the release archive")
    parser.add_argument("--beside", type=Path, help="Also place the verified model beside this development executable")
    args = parser.parse_args()
    source = args.archive or (CACHE if CACHE.is_file() else None)
    with (source.open("rb") if source else urllib.request.urlopen(URL, timeout=90)) as stream:
        data = stream.read(ARCHIVE_SIZE + 1)
    model, _ = unpack(data)
    if source != CACHE:
        CACHE.parent.mkdir(parents=True, exist_ok=True)
        CACHE.write_bytes(data)
    if args.beside:
        if not args.beside.is_file() or (
            args.beside.suffix.lower() != ".exe" and args.beside.name not in {"moxim", "Manga"}
        ):
            parser.error("Use the path to the development executable")
        args.beside.with_name(NAME).write_bytes(model)
    print(f"Verified {NAME} ({MODEL_HASH})")


if __name__ == "__main__":
    main()

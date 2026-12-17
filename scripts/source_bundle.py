"""Build a standalone Git bundle and verify it in an empty repository."""

import argparse
from pathlib import Path
import re
import subprocess
import tempfile
from zipfile import ZipFile

from package_client import PORTABLE, ROOT, VERSION, rust_sources, write_hashes
from package_relay import PACKAGE as RELAY, verify as verify_relay
from installer import SETUP
from sdk import NAME


def git(*args, cwd=ROOT):
    return subprocess.check_output(["git", *args], cwd=cwd).decode("utf-8").strip()


def create(path: Path, release: bool) -> str:
    head = git("rev-parse", "HEAD")
    if git("rev-parse", "refs/heads/main") != head or git("status", "--porcelain"):
        raise ValueError("Commit the changes on main before creating the bundle.")
    if git("rev-parse", "--is-shallow-repository") != "false":
        raise ValueError("The bundle requires the full main history.")
    # Only explicitly selected refs. No remotes, other branches, notes, stashes or reflogs.
    tags = [tag for tag in git("tag", "--merged", head).splitlines()
            if re.fullmatch(r"v\d+\.\d+\.\d+", tag)]
    if release and (f"v{VERSION}" not in tags or git("rev-list", "-1", f"v{VERSION}") != head):
        raise ValueError(f"Tag the release commit as v{VERSION}.")
    git("bundle", "create", path, "HEAD", "refs/heads/main", *["refs/tags/" + t for t in tags])
    with tempfile.TemporaryDirectory(prefix="moxim-verify-") as td:
        # A clone must not depend on any objects from the original repository.
        checkout = Path(td) / "clone"
        git("clone", "--quiet", path, checkout)
        git("fsck", "--full", "--strict", cwd=checkout)
        if git("rev-parse", "HEAD", cwd=checkout) != head or git("status", "--porcelain", cwd=checkout):
            raise ValueError("The clone differs from its source.")
        for item in rust_sources():
            if item.read_bytes() != (checkout / item.relative_to(ROOT)).read_bytes():
                raise ValueError(f"The clone contains different bytes for {item.name}.")
    return head


def check_sources(source: Path) -> None:
    with ZipFile(source) as archive:
        expected = {"Moxim-fonte/MANIFEST.txt"}
        for file in rust_sources():
            name = "Moxim-fonte/" + file.relative_to(ROOT).as_posix()
            if archive.read(name) != file.read_bytes():
                raise ValueError("The source archive is from another revision. Rebuild the packages.")
            expected.add(name)
        if sorted(archive.namelist()) != sorted(expected):
            raise ValueError("The source file list differs from the tracked files.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test", "--teste", action="store_true", help="Verify the clone without replacing packages")
    parser.add_argument("--output", "--destino", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    dest = args.output.resolve()
    dest.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="moxim-repo-", dir=dest) as tmp:
        staged = Path(tmp) / f"Moxim-{VERSION}.bundle"
        head = create(staged, not args.test)
        print("Verified clone", head)
        if args.test:
            return
        sources = dest / f"Moxim-fonte-{VERSION}.zip"
        check_sources(sources)
        relay = dest / RELAY
        extras = []
        if relay.exists():
            verify_relay(relay)
            extras.append(relay)
        bundle = staged.replace(dest / staged.name)
        write_hashes(dest, dest / SETUP, dest / PORTABLE, sources, dest / f"{NAME}.zip",
                     *extras, bundle)


if __name__ == "__main__":
    main()

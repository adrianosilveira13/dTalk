"""Test the release signer and prepare an isolated fixture for the Windows handoff test."""
import io
import json
from pathlib import Path
import sys
import tarfile
import tempfile
import time
import unittest
from unittest.mock import patch

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import load_pem_private_key

import release
import sign_desktop
import voice_model
from package_client import check_embedded_channel


def fixture_config(key):
    return {"repository": "test/fixture", "product": "org.example.dtalk.fixture",
            "public_key": key.public_key().public_bytes_raw().hex()}


def make_fixture(directory):
    setup = directory / "Manga-Teste-Instalador.exe"
    key = Ed25519PrivateKey.generate()
    config = fixture_config(key)
    signed = release.sign(config, release.VERSION, setup, key, int(time.time()))
    release.verify(config, release.VERSION, setup, signed, int(time.time()))
    (directory / "test-channel.json").write_text(json.dumps(config), encoding="ascii")
    (directory / release.MANIFEST).write_bytes(signed)
    print("Temporary test channel ready. The private key was never written to disk.")


class Signing(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.dir = Path(directory.name)
        self.file = self.dir / release.setup_name(release.VERSION)
        self.file.write_bytes(b"MZ synthetic installer")
        self.key = Ed25519PrivateKey.generate()
        self.config = fixture_config(self.key)
        self.now = 1_800_000_000
        self.data = release.sign(self.config, release.VERSION, self.file, self.key, self.now)

    def test_offline_indices_match_original_packages_and_public_key(self):
        for target, name in sign_desktop.ASSETS.values():
            if target != release.WINDOWS:
                magic = b"PK\x03\x04" if target == release.MACOS else b"\x1f\x8b\x08"
                (self.dir / name).write_bytes(magic + b"fixture")
        records = sign_desktop.identities(self.config, self.dir)
        out = self.dir / "signed.zip"
        with self.assertRaises(ValueError):
            sign_desktop.sign(self.config, records, Ed25519PrivateKey.generate(), self.now, out)
        sign_desktop.sign(self.config, records, self.key, int(time.time()), out)
        result = sign_desktop.verify(self.config, self.dir, out)
        self.assertEqual(set(result), set(sign_desktop.ASSETS))
        self.file.write_bytes(b"MZ changed")
        with self.assertRaises(ValueError):
            sign_desktop.verify(self.config, self.dir, out)

    def test_macos_update_is_bound_to_the_arm64_zip(self):
        package = self.dir / f"Manga-macOS-{release.VERSION}-arm64.zip"
        package.write_bytes(b"PK\x03\x04synthetic package")
        data = release.sign(self.config, release.VERSION, package, self.key, self.now, target=release.MACOS)
        release.verify(self.config, release.VERSION, package, data, self.now, target=release.MACOS)
        with self.assertRaises(ValueError):
            release.verify(self.config, release.VERSION, self.file, data, self.now)
        package.write_bytes(b"PK\x03\x04changed")
        with self.assertRaises(ValueError):
            release.verify(self.config, release.VERSION, package, data, self.now, target=release.MACOS)

    def test_voice_model_rejects_unverified_files_before_parsing(self):
        with patch.object(voice_model.tarfile, "open") as parse, self.assertRaises(ValueError):
            voice_model.unpack(b"unverified archive")
        parse.assert_not_called()
        with self.assertRaises(ValueError):
            voice_model.check_weights(b"wrong model")

    def test_key_storage(self):
        path = self.dir / "offline.pem"
        secret = b"test passphrase only"
        public = release.generate(path, secret)
        self.assertIn(b"BEGIN ENCRYPTED PRIVATE KEY", path.read_bytes())
        key = load_pem_private_key(path.read_bytes(), secret)
        self.assertEqual(public, key.public_key().public_bytes_raw().hex())
        with self.assertRaises(FileExistsError):
            release.generate(path, secret)
        with self.assertRaises(ValueError):
            release.generate(release.ROOT / "unsafe.pem", secret)

    def test_stale_client_from_another_build_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "different update channel"):
            check_embedded_channel(self.file)
        self.file.write_bytes(b"MZ test" + release.CHANNEL.read_bytes() + b"end")
        check_embedded_channel(self.file)

    def test_signed_release(self):
        record = release.verify(self.config, release.VERSION, self.file, self.data, self.now)
        self.assertEqual(record["size"], self.file.stat().st_size)
        self.assertEqual(record["sha256"], release.digest(self.file))
        with self.assertRaises(ValueError):
            release.verify(self.config, release.VERSION, self.file, self.data, self.now + release.LIFETIME)
        with self.assertRaises(ValueError):
            release.verify(self.config, release.VERSION, self.file, self.data, self.now - 301)
        self.file.write_bytes(b"MZ wrong file")
        with self.assertRaises(ValueError):
            release.verify(self.config, release.VERSION, self.file, self.data, self.now)

    def test_invalid_channel_and_bad_signature(self):
        duplicate = self.data.replace(b'{\n  "signed"', b'{\n  "signed": "", "signed"', 1)
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            release.verify(self.config, release.VERSION, self.file, duplicate, self.now)
        envelope = json.loads(self.data)
        envelope["signature"] = envelope["signature"].upper()
        with self.assertRaisesRegex(ValueError, "Malformed"):
            release.verify(self.config, release.VERSION, self.file, json.dumps(envelope).encode(), self.now)
        bad = {**self.config, "repository": "../elsewhere"}
        with self.assertRaises(ValueError):
            release.sign(bad, release.VERSION, self.file, self.key, self.now)
        with self.assertRaises(ValueError):
            release.sign(self.config, release.VERSION, self.file, Ed25519PrivateKey.generate(), self.now)
        with self.assertRaises(InvalidSignature):
            release.verify(self.config, release.VERSION, self.file,
                           self.data.replace(b"stable", b"beta"), self.now)
        for version in ["1.2.3.exe", "../path", "0.1", "01.02.03", "2.0.65536"]:
            with self.assertRaises(ValueError):
                release.version_tuple(version)

    def test_identical_keys_never_authorize_the_other_platform(self):
        archive = self.dir / f"Manga-Linux-{release.VERSION}-x86_64.tar.gz"
        archive.write_bytes(b"\x1f\x8b\x08synthetic fixture")
        data = release.sign(self.config, release.VERSION, archive, self.key, self.now,
                            target=release.LINUX)
        info = release.verify(self.config, release.VERSION, archive, data, self.now,
                              target=release.LINUX)
        self.assertEqual(info["target"], "linux-x86_64")
        self.assertEqual(info["sha256"], release.digest(archive))
        with self.assertRaises(ValueError):
            release.verify(self.config, release.VERSION, archive, self.data, self.now,
                           target=release.LINUX)
        with self.assertRaises(ValueError):
            release.verify(self.config, release.VERSION, self.file, data, self.now)
        with self.assertRaises(ValueError):
            release.sign(self.config, release.VERSION, self.file, self.key, self.now,
                         target=release.LINUX)
        archive.write_bytes(archive.read_bytes() + b"x")
        with self.assertRaises(ValueError):
            release.verify(self.config, release.VERSION, archive, data, self.now,
                           target=release.LINUX)

    def test_publish_is_disabled_without_a_real_channel(self):
        with patch.object(release.subprocess, "check_output") as run, self.assertRaises(ValueError):
            release.publish({**self.config, "public_key": None}, "gh", "Example")
        run.assert_not_called()

    def dry_publish(self, damage_draft=False, with_source=False, damage_source=False, damage_legacy=False,
                    linux=False, damage_linux=False, portable=False, damage_portable=False, damage_checks=False,
                    tools=False, damage_tools=False, damage_linux_manifest=False):
        legacy = self.dir / f"Moxim-Setup-{release.VERSION}-x64.exe"
        legacy.write_bytes(self.file.read_bytes())
        calls = []
        checks = self.dir / f"Manga-{release.VERSION}-SHA256SUMS.txt"
        zip_path = self.dir / f"Manga-Windows-{release.VERSION}-x64.zip"
        sdk = self.dir / "sdk.zip"
        if tools:
            sdk.write_bytes(b"protocol test")
        if portable:
            zip_path.write_bytes(b"portable archive")
        sha = "0" * 40
        source = self.dir / "FFmpeg-8.1.2-source.zip" if with_source else None
        if source:
            source.write_bytes(b"synthetic source")
        if linux:
            root = f"Manga-Linux-{release.VERSION}-x86_64"
            archive = self.dir / f"{root}.tar.gz"
            checksum = self.dir / f"{archive.name}.sha256"
            with tarfile.open(archive, "w:gz") as bundle:
                for path in ["Manga", "Manga.png", "instalar.sh", "LEIA-ME.txt",
                             "dfn3_ll.nnef.tar", "licencas/dependencias.txt", "docs/quickstart.txt"]:
                    item = tarfile.TarInfo(f"{root}/{path}")
                    data = b"\x7fELF\x02\x01" + bytes(12) + b"\x3e\x00" if path == "Manga" else b"fixture"
                    item.size = len(data)
                    item.mode = 0o755 if path == "Manga" else 0o644
                    bundle.addfile(item, io.BytesIO(data))
            checksum.write_bytes(f"{release.digest(archive)}  {archive.name}\n".encode("ascii"))
            manifest = self.dir / release.LINUX_MANIFEST
            with patch.object(release, "DIST", self.dir), patch.object(release, "revision", return_value=sha), \
                    patch.object(release.time, "time", return_value=self.now):
                release.prepare_manifests(self.config, self.key, sha, linux=True)
            self.assertEqual((self.dir / release.MANIFEST).read_bytes(), self.data)
            self.assertEqual((self.dir / "release-commit.txt").read_text().strip(), sha)
            self.assertNotEqual(self.data, manifest.read_bytes())
        (self.dir / "release-commit.txt").write_text(sha, encoding="ascii")
        (self.dir / release.MANIFEST).write_bytes(self.data)

        def fake(argv, **kwargs):
            calls.append(argv)
            if argv[1:3] == ["api", "user"]:
                return "test"
            if argv[1] == "api" and argv[2].endswith("/commits/main"):
                return sha
            if argv[1] == "api":
                return ""
            if argv[1:3] == ["release", "download"]:
                target = Path(argv[argv.index("--dir") + 1])
                self.assertIn(checks.name, argv)
                self.assertIn(release.digest(self.file), checks.read_text())
                (target / checks.name).write_bytes(b"bad" if damage_checks else checks.read_bytes())
                if tools:
                    self.assertIn(sdk.name, argv)
                    self.assertIn(f"{release.digest(sdk)}  {sdk.name}", checks.read_text())
                    (target / sdk.name).write_bytes(b"bad" if damage_tools else sdk.read_bytes())
                if portable:
                    self.assertIn(zip_path.name, argv)
                    self.assertIn(f"{release.digest(zip_path)}  {zip_path.name}\n", checks.read_text())
                    (target / zip_path.name).write_bytes(b"bad" if damage_portable else zip_path.read_bytes())
                (target / release.MANIFEST).write_bytes(self.data)
                (target / legacy.name).write_bytes(b"wrong legacy" if damage_legacy else legacy.read_bytes())
                (target / self.file.name).write_bytes(b"MZ wrong" if damage_draft else self.file.read_bytes())
                if source:
                    self.assertIn(source.name, argv)
                    (target / source.name).write_bytes(b"wrong source" if damage_source else source.read_bytes())
                if linux:
                    for file in [archive, checksum, manifest]:
                        self.assertIn(file.name, argv)
                        (target / file.name).write_bytes(file.read_bytes())
                    if damage_linux_manifest:
                        (target / manifest.name).write_bytes(self.data)
                    if damage_linux:
                        (target / archive.name).write_bytes(b"changed")
            return ""

        with patch.object(release, "DIST", self.dir), patch.object(release, "revision", return_value=sha), \
                patch.object(release, "portable_asset", return_value=zip_path), \
                patch.object(release.time, "time", return_value=self.now), \
                patch.object(release.subprocess, "check_output", side_effect=fake):
            if any((damage_draft, damage_source, damage_legacy, damage_linux, damage_linux_manifest,
                    damage_portable, damage_checks, damage_tools)):
                with self.assertRaises(ValueError):
                    release.publish(self.config, "no-network", "Test", source, linux=linux, portable=portable, developer_tools=tools)
            else:
                release.publish(self.config, "no-network", "Test", source, linux=linux, portable=portable, developer_tools=tools)
        draft = next(c for c in calls if c[1:3] == ["release", "create"])
        title = "Windows and Linux" if linux else "Windows"
        self.assertEqual(draft[draft.index("--title") + 1], f"Manga {release.VERSION} for {title}")
        if linux:
            self.assertIn(str(archive), draft)
            self.assertIn(str(checksum), draft)
            self.assertIn(str(manifest), draft)
            self.assertIn(release.digest(archive), draft[draft.index("--notes") + 1])
        self.assertIn(str(self.dir / f"Manga-Setup-{release.VERSION}-x64.exe"), draft)
        self.assertIn(str(legacy), draft)
        if source:
            self.assertIn(str(source.resolve()), draft)
            self.assertIn(release.digest(source), draft[draft.index("--notes") + 1])
        return [c[2] for c in calls if c[1] == "release"]

    def test_checksums_and_portable_must_match(self):
        self.assertEqual(self.dry_publish(portable=True, damage_portable=True), ["create", "download"])
        self.assertEqual(self.dry_publish(damage_checks=True), ["create", "download"])
        self.assertEqual(self.dry_publish(portable=True, linux=True, with_source=True), ["create", "download", "edit"])

    def test_sources_are_bound_to_the_revision(self):
        from zipfile import ZipFile
        candidate, reference = self.dir / "sdk.zip", self.dir / "source.zip"
        with ZipFile(reference, "w") as archive:
            archive.writestr("sdk/README.md", "current")
        for text, extra in (("current", False), ("invalid", False), ("current", True)):
            with ZipFile(candidate, "w") as archive:
                archive.writestr("sdk/README.md", text)
                if extra:
                    archive.writestr("sdk/local", "test")
            if text == "current" and not extra:
                release.compare_zip_contents(candidate, reference)
            else:
                with self.assertRaises(ValueError):
                    release.compare_zip_contents(candidate, reference)

    def test_developer_packages_are_verified_before_publishing(self):
        with patch.object(release, "developer_assets", return_value=[self.dir / "sdk.zip"]) as packages:
            self.assertEqual(self.dry_publish(tools=True), ["create", "download", "edit"])
            self.assertTrue(packages.called)
            self.assertEqual(self.dry_publish(tools=True, damage_tools=True), ["create", "download"])

    def test_windows_installer_includes_all_portable_license_notices(self):
        from installer import PAYLOAD

        notices = {f"licencas/{file.name}" for file in (release.ROOT / "licenses").glob("*.txt")}
        self.assertIn("licencas/Unicode.txt", notices)
        self.assertFalse(notices.difference(PAYLOAD))
        self.assertEqual(len(PAYLOAD), len(set(PAYLOAD)))

    def test_reject_wrong_portable_build(self):
        from package_client import PORTABLE
        (self.dir / PORTABLE).touch()
        app = self.dir / "target/x86_64-pc-windows-gnu/release/moxim.exe"
        app.parent.mkdir(parents=True)
        app.write_bytes(b"expected")
        (self.dir / "GuiaManga.exe").write_bytes(b"guide")

        def unpack(_path, stage):
            (stage / "Manga.exe").write_bytes(b"other")
            (stage / "GuiaManga.exe").write_bytes(b"guide")

        with patch("installer.unpack", side_effect=unpack):
            with self.assertRaisesRegex(ValueError, "differs"):
                release.portable_asset(self.dir, self.dir)
            app.write_bytes(b"other")
            self.assertEqual(release.portable_asset(self.dir, self.dir), self.dir / PORTABLE)

    def test_joint_release_checks_linux_before_publishing(self):
        self.assertEqual(self.dry_publish(linux=True, damage_linux=True), ["create", "download"])
        self.assertEqual(self.dry_publish(linux=True, damage_linux_manifest=True), ["create", "download"])
        self.assertEqual(self.dry_publish(linux=True, with_source=True), ["create", "download", "edit"])

    def test_only_a_verified_draft_can_be_published(self):
        self.assertEqual(self.dry_publish(True), ["create", "download"])
        self.assertEqual(self.dry_publish(damage_legacy=True), ["create", "download"])
        self.assertEqual(self.dry_publish(False), ["create", "download", "edit"])

    def test_source_is_verified_before_publication(self):
        self.assertEqual(self.dry_publish(with_source=True, damage_source=True), ["create", "download"])
        self.assertEqual(self.dry_publish(with_source=True), ["create", "download", "edit"])


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--fixture":
        make_fixture(Path(sys.argv[2]))
    else:
        unittest.main()

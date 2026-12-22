"""Check native preview selection, cleanup and isolation without launching an app."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import package_chat_preview as preview


class NativePreview(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.debug = self.root / "debug"
        self.debug.mkdir()
        self.client = self.debug / "moxim"
        self.markers = b"p2p-chat-preview p2p-chat-review qa-review-request"

    def test_demo_has_selectable_subfolders_and_an_audio_file_larger_than_ten_mib(self):
        preview.sample_folder(self.root)
        folder = self.root / "Amostras" / "Circuito do Vale"
        files = {p.relative_to(folder).as_posix(): p for p in folder.rglob("*") if p.is_file()}
        self.assertEqual(len(files), 6)
        self.assertNotEqual(files["Etapa 1/Pista.txt"].read_bytes(), files["Etapa 2/Pista.txt"].read_bytes())
        track = files["Treino/Volta.wav"]
        self.assertEqual(track.stat().st_size, 11_520_044)
        with preview.wave.open(str(track), "rb") as audio:
            self.assertEqual(audio.getnframes(), audio.getframerate() * 120)

    def test_each_host_runs_its_own_copy_and_removes_the_scratch_directory(self):
        for name, magic, ext in (("darwin", preview.MACOS, ""), ("linux", preview.LINUX, ""),
                                 ("win32", preview.WINDOWS, ".exe")):
            with self.subTest(name=name), patch.object(preview.sys, "platform", name):
                data = magic + self.markers + preview.VERSION.encode()
                self.client.write_bytes(data)

                def run(argv, *, check, cwd):
                    self.assertTrue(check)
                    self.assertEqual(argv, [cwd / ("Experimentar-Manga" + ext)])
                    self.assertEqual(cwd.parent, self.debug)
                    client = cwd / "recursos" / ("Manga-QA" + ext)
                    self.assertEqual(client.read_bytes(), data)
                    self.assertFalse(client.samefile(self.client))

                with patch.object(preview, "build_launcher", side_effect=lambda path, suffix:
                                  path / ("Experimentar-Manga" + suffix)), \
                        patch.object(preview.subprocess, "run", side_effect=run) as runner:
                    preview.run_native(self.client)
                    runner.assert_called_once()
                self.assertEqual(list(self.debug.iterdir()), [self.client])

    def test_only_the_preview_and_debug_profiles_can_run_the_fixtures(self):
        for profile in ("chat-preview", "debug", "release"):
            with self.subTest(profile=profile):
                client = self.root / profile / "moxim"
                client.parent.mkdir(exist_ok=True)
                client.write_bytes(preview.LINUX + self.markers + preview.VERSION.encode())
                if profile == "release":
                    with self.assertRaises(ValueError):
                        preview.check_client(client, preview.LINUX)
                else:
                    preview.check_client(client, preview.LINUX)

    def test_do_not_run_a_release_foreign_or_incomplete_client(self):
        with patch.object(preview.sys, "platform", "linux"), patch.object(preview.subprocess, "run") as runner:
            for data in (b"", preview.LINUX, preview.MACOS + self.markers + preview.VERSION.encode(),
                         preview.LINUX + self.markers, preview.LINUX + preview.VERSION.encode()):
                self.client.write_bytes(data)
                with self.assertRaises(ValueError):
                    preview.run_native(self.client)
            release = self.root / "moxim"
            release.write_bytes(preview.LINUX + self.markers + preview.VERSION.encode())
            with self.assertRaises(ValueError):
                preview.run_native(release)
            runner.assert_not_called()

    def test_failed_launcher_build_also_cleans_the_scratch_directory(self):
        self.client.write_bytes(preview.LINUX + self.markers + preview.VERSION.encode())
        with patch.object(preview.sys, "platform", "linux"), \
                patch.object(preview, "build_launcher", side_effect=OSError("compiler unavailable")), \
                self.assertRaises(OSError):
            preview.run_native(self.client)
        self.assertEqual(list(self.debug.iterdir()), [self.client])


if __name__ == "__main__":
    unittest.main()

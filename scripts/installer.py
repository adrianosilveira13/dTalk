#!/usr/bin/env python3
"""Build the Windows installer from the portable archive. Requires NSIS 3 and rustc."""
from __future__ import annotations

import argparse
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess
import tempfile
from zipfile import ZipFile

from package_client import PORTABLE, ROOT, VERSION, check_embedded_channel, source_zip, write_hashes
from sdk import sdk_zip
import voice_model

SETUP = f"Manga-Setup-{VERSION}-x64.exe"
TEST_SETUP = "Manga-Teste-Instalador.exe"
BINARIES = ["Manga.exe", "GuiaManga.exe", "ffmpeg.exe"]
UNINSTALL = "Desinstalar.exe"
# Accept only the distribution layout. Never copy from a local installation.
DOCS = ["LEIA-ME.txt", "Quickstart.txt", "licencas/Rust/COPYRIGHT-library.html"]
DOCS += ["licencas/" + name + ".txt" for name in (
    "DroidSansFallback", "FFmpeg-README", "FFmpeg-GPL", "Manrope", "Phosphor", "SpaceGrotesk", "Unicode",
    "egui-phosphor", "dependencias", "Protocolo", "dTalk-MIT",
)]
DOCS += ["licencas/Rust/licenses/" + name + ".txt" for name in (
    "Apache-2.0", "BSD-2-Clause", "CC-BY-SA-4.0", "GCC-exception-3.1",
    "GPL-2.0-only", "GPL-3.0-or-later", "ISC", "LLVM-exception", "MIT",
    "NCSA", "OFL-1.1", "Unicode-3.0",
)]
PAYLOAD = BINARIES + [voice_model.NAME] + DOCS + [voice_model.NOTICE]


def unpack(archive: Path, stage: Path):
    with ZipFile(archive) as src:
        if sorted(src.namelist()) != sorted("Manga/" + f for f in PAYLOAD):
            raise ValueError("Unexpected file list in the portable archive.")
        for name in PAYLOAD:
            out = stage / name
            out.parent.mkdir(parents=True, exist_ok=True)
            with src.open("Manga/" + name) as body, out.open("xb") as fh:
                shutil.copyfileobj(body, fh, length=1024 * 1024)
            if name in BINARIES:
                with out.open("rb") as fh:
                    if fh.read(2) != b"MZ":
                        raise ValueError("The archive contains an invalid executable.")
    voice_model.check_weights((stage / voice_model.NAME).read_bytes())
    check_embedded_channel(stage / "Manga.exe")
    guide = stage / "LEIA-ME.txt"
    txt = guide.read_text(encoding="utf8")
    txt = txt.replace("Extraia a pasta inteira e abra Manga.exe. Mantenha ffmpeg.exe e o arquivo\n"
                      "dfn3_ll.nnef.tar junto dele. Não extraia o arquivo .tar.",
                      "Abra o Manga pelo menu Iniciar. O instalador inclui o FFmpeg e o filtro de voz.")
    guide.write_text(txt, encoding="utf8", newline="\r\n")


def manifest(stage: Path):
    # Use the same file list to extract, replace and remove files.
    kib = sum((stage / name).stat().st_size for name in PAYLOAD) // 1024 + 450
    lines = [f"!define SIZE_KIB {kib}", "!macro ExtractFiles"]
    cwd = ""
    for name in PAYLOAD:
        path = PurePosixPath(name)
        folder = str(path.parent).replace("/", "\\")
        if folder != cwd:
            cwd = folder
            lines += ['  SetOutPath "$Stage' + ("\\" + folder if folder != "." else "") + '"',
                      '  IfErrors preparation_failed']
        lines += [f'  File "/oname={path.name}" "${{INPUT}}/{name}"', '  IfErrors preparation_failed']
    lines += ["!macroend", "!macro ForFiles action"]
    for member in [*PAYLOAD, UNINSTALL]:
        lines += ['  !insertmacro ${action} "' + member.replace("/", "\\") + '"']
    lines += ["!macroend", ""]
    (stage / "manifest.nsh").write_text("\n".join(lines), encoding="utf8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test", "--teste", action="store_true", help="Use separate registry keys and a test directory")
    parser.add_argument("--output", "--destino", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    dest = args.output.resolve()
    package = dest / PORTABLE
    name = TEST_SETUP if args.test else SETUP
    if not re.fullmatch(r"\d+\.\d+\.\d+", VERSION):
        raise ValueError("Invalid release version.")
    with tempfile.TemporaryDirectory(prefix="moxim-build-", dir=dest) as td:
        stage = Path(td)
        unpack(package, stage)
        manifest(stage)
        art = stage / "painel"
        subprocess.run(["rustc", "--edition=2024", "-O", ROOT / "installer/painel.rs", "-o", art], check=True)
        subprocess.run([art, stage / "painel.bmp"], check=True)
        cmd = ["makensis", "-V3", "-INPUTCHARSET", "UTF8", "-WX",
               "-DINPUT=" + str(stage), "-DSETUP=" + str(stage / name), "-DVERSION=" + VERSION]
        if args.test:
            cmd.append("-DTESTE")
        subprocess.run([*cmd, ROOT / "installer/moxim.nsi"], check=True)
        (stage / name).replace(dest / name)
    if not args.test:
        # Earlier clients derive this exact filename from the signed version.
        legacy = dest / f"Moxim-Setup-{VERSION}-x64.exe"
        shutil.copyfile(dest / name, legacy)
        write_hashes(dest, dest / name, legacy, package, source_zip(dest), sdk_zip(dest))


if __name__ == "__main__":
    main()

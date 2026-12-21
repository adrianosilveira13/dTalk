#!/usr/bin/env python3
"""Generate the offline text picker from CLDR 49 and UCD 18.

Inputs are the Unicode data files, e.g. cldr-emoji-annotation and unicode-ucd
on Fedora. The desktop build uses the checked-in TSV and needs neither package.
Run "python3 scripts/emoji_catalog.py --check" to verify a local regeneration.
"""
import argparse
from pathlib import Path
import re
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "assets/emoji.tsv"
LANGUAGES = ("pt", "en", "es", "fr", "zh", "ja")
# CLDR annotation order. Flags and other symbols share the last tab.
SECTIONS = "😀👋🐵🍇🌍🎃👓🏧"


def bases(path):
    points = set()
    for line in path.read_text(encoding="utf-8").splitlines():
        match = re.fullmatch(r"([0-9A-F.]+)\s*;\s*Emoji\s*# E([0-9.]+)\s+.*", line)
        # Use the repertoire up to Emoji 16 for the reference desktop fonts.
        if not match or float(match[2]) > 16:
            continue
        span = match[1].split("..")
        for n in range(int(span[0], 16), int(span[-1], 16) + 1):
            if n > 127 and not 0x1F3FB <= n <= 0x1F3FF and not 0x1F9B0 <= n <= 0x1F9B3:
                points.add(chr(n))
    return points


def annotations(path):
    names = {}
    keywords = {}
    for node in ET.parse(path).iter("annotation"):
        cp = node.attrib["cp"]
        if node.get("alt") is not None or node.text in (None, "↑↑↑", "∅∅∅"):
            continue
        if node.get("type") == "tts":
            names[cp] = node.text
        else:
            keywords[cp] = node.text
    return names, keywords


def generate(root):
    points = bases(root / "ucd/emoji/emoji-data.txt")
    common = root / "cldr/common"
    derived, _ = annotations(common / "annotationsDerived/en.xml")
    data = {lang: annotations(common / f"annotations/{lang}.xml") for lang in LANGUAGES}
    section = 0
    lines = []
    for icon in data["en"][0]:
        if icon not in points:
            continue
        if icon in SECTIONS:
            section += 1
            assert icon == SECTIONS[section - 1]
        assert section
        tone = all(icon + shade in derived for shade in "🏻🏼🏽🏾🏿")
        fields = [icon, str(section), str(int(tone))]
        for titles, keywords in data.values():
            title = titles[icon]
            tags = keywords.get(icon, "").split(" | ")
            tags = [t for t in tags if t and t != title]
            assert title and not any(c in title for c in "\t\n|")
            fields.append("|".join([title, *tags]))
        lines.append("\t".join(fields) + "\n")
    assert len(lines) == 1383 and section == len(SECTIONS)
    return "".join(lines).encode("utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--unicode", type=Path, default=Path("/usr/share/unicode"))
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    raw = generate(args.unicode)
    if args.check:
        if raw != OUTPUT.read_bytes():
            raise SystemExit("The generated emoji data does not match assets/emoji.tsv")
    else:
        OUTPUT.write_bytes(raw)

#!/usr/bin/env python3
"""Render the same Markdown used by implementers in a self-contained local guide."""

from html import escape
from pathlib import Path
import re
import tomllib
import unicodedata

from markdown_it import MarkdownIt

ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "docs"
LOCALIZED = DOCS / "pt-BR"
GUIDE = LOCALIZED / "guide"
OUTPUT = ROOT / "dist" / "guia"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf8"))["workspace"]["package"]["version"]

CHAPTERS = {
    "README": "Overview",
    "encoding": "Encodings and trust",
    "transports": "Transport profiles",
    "admission": "Admission and permissions",
    "sessions": "Discovery and sessions",
    "wall": "Server backgrounds",
    "chat": "Chat replication",
    "hub": "Server file hub",
    "media": "Real-time media",
    "conformance": "Implementation and tests",
}

NAV = {
    "/p2p": ("Primeiro servidor", "Setup (PT)"),
    "/metricas": ("Métricas", "Metrics (PT)"),
    "/protocol": ("Protocol · EN", "Protocol"),
    "/pacotes": ("Arquivos", "Files (PT)"),
}


def read(path):
    return path.read_text(encoding="utf-8")


def page(path, title, body, css, english=False):
    language, skip, sub, close, note = (
        ("en", "Skip to content", "Local guide", "Stop local guide",
         "This guide runs on this PC. Reopen it from the Start menu under Guia do Manga.")
        if english else
        ("pt-BR", "Pular para o conteúdo", "Guia local", "Encerrar guia local",
         "Este guia roda neste PC. Para reabrir, procure Guia do Manga no menu Iniciar.")
    )
    nav = []
    for route, labels in NAV.items():
        active = ' aria-current="page"' if route == path else ""
        nav.append(f'<a href="{route}"{active}>{labels[int(english)]}</a>')
    filename = path.lstrip("/") or "inicio"
    rendered = f"""<!doctype html>
<html lang="{language}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{escape(title)} · Manga {VERSION}</title>
<link rel="icon" href="/icone.png">
<link rel="stylesheet" href="/base.css">
<link rel="stylesheet" href="/{css}.css">
</head>
<body id="top">
<a class="skip" href="#main">{skip}</a>
<header class="top">
 <div class="wrap bar">
 <a class="brand" href="/"><img width="37" height="37" alt="" src="/icone.png">Manga<small>{sub}</small></a>
 <nav>{"".join(nav)}</nav>
 </div>
</header>
{body.replace("@VERSION@", VERSION)}
<footer><div class="wrap"><p>{note}</p>
<form method="post" action="/encerrar"><button type="submit">{close}</button></form>
</div></footer>
</body></html>
"""
    (OUTPUT / (filename + ".html")).write_text(rendered, encoding="utf-8", newline="\n")


# The same Markdown is read on GitHub and in the offline Windows guide.
# Map repository links to the equivalent pages served by the local viewer.
LOCAL_ROUTES = {
    "https://github.com/adrianosilveira13/dTalk-releases/releases/latest": "/pacotes",
    "../../mesh/relay/README.md#build-or-unpack": "/pacotes#relay",
    "relay.md": "/p2p#relay",
    "metricas.md": "/medicoes",
    "metricas.md#como-ler-o-painel": "/metricas",
}


def destination(url, *, localized=False):
    if localized:
        if url in LOCAL_ROUTES:
            return LOCAL_ROUTES[url]
        if re.fullmatch(r"guide/[\w-]+\.png", url) and (LOCALIZED / url).is_file():
            return "/" + url.removeprefix("guide/")
        if url.startswith(("../protocol/", "../../tests/network-lab/")):
            return "/protocol" + destination(url)
    if url.startswith(("https://", "/")):
        return url
    name = url.rsplit("/", 1)[-1]
    if url in ("../../protocol/src/emoji.rs", "../../mesh/src/attachment.rs"):
        return "/" + name
    if name == "vectors.json":
        return "/vectors.json"
    if name == "schema.json":
        return "/schema.json"
    path, marker, section = url.partition("#")
    if path.endswith("network-lab/README.md"):
        return "#network-lab" + ("-" + slug(section) if marker else "")
    if url.endswith("mesh/relay/README.md"):
        return "#private-relay"
    if url.endswith("python/README.md"):
        return "#python"
    if url.endswith("Protocolo.txt"):
        return "/license.txt"
    if url.endswith("network-privacy.md"):
        return "#network-privacy"
    if url.endswith("local-privacy.md"):
        return "#local-privacy"
    if url.endswith("protocol/README.md"):
        return "#overview"
    part = path.rsplit("/", 1)[-1].removesuffix(".md")
    if part in CHAPTERS:
        prefix = "overview" if part == "README" else part
        return "#" + prefix + ("-" + slug(section) if marker else "")
    raise ValueError(f"Unknown link {url}")


def slug(name):
    chars = unicodedata.normalize("NFKD", name).encode("ascii", "ignore").decode().lower()
    return re.sub("[^a-z0-9]+", "-", chars).strip("-")


def chapter(path, prefix, contents=None):
    md = MarkdownIt("commonmark", {"html": False}).enable("table")
    tokens = md.parse(read(path))
    localized = path.parent == LOCALIZED
    for i, tok in enumerate(tokens):
        if tok.type == "heading_open":
            label = tokens[i+1].content
            anchor = prefix if tok.tag == "h1" else f"{prefix}-{slug(label)}"
            tok.attrSet("id", anchor)
            if contents is not None and tok.tag == "h2":
                contents[anchor] = label
            if prefix not in ("tutorial", "medicoes", "testes", "overview"):
                tok.tag = "h" + str(int(tok.tag[1]) + 1)
                tokens[i+2].tag = tok.tag
        for child in tok.children or []:
            if child.type == "link_open":
                child.attrSet("href", destination(child.attrGet("href"), localized=localized))
            if child.type == "image":
                child.attrSet("src", destination(child.attrGet("src"), localized=localized))
    result = md.renderer.render(tokens, md.options, {})
    # Inline styles are forbidden by the local guide's content security policy.
    result = re.sub(r' style="text-align:(left|right|center)"', r' class="align-\1"', result)
    result = result.replace("<table>", '<div class="scroller" tabindex="0"><table>')
    result = result.replace("</table>", "</table></div>")
    return '<section class="chapter">' + result + "</section>"


def book(text, contents, english):
    nav = "".join(f'<a href="#{key}">{escape(label)}</a>' for key, label in contents.items())
    assets = ('<a class="asset" href="/schema.json">Schema</a>'
              '<a class="asset" href="/vectors.json">Vectors</a>'
              '<a class="asset" href="/license.txt">MIT</a>') if english else ""
    index, top, label = (("Contents", "Back to top", "Client implementation guide")
                         if english else ("Nesta página", "Voltar ao topo", "Guia para Windows 11 x64"))
    return f"""<main class="wrap manual" id="main">
    <nav class="contents" aria-label="{index}">
      <div class="eyebrow">{index}</div>{nav}{assets}
      <a class="toplink" href="#top">{top} ↑</a>
    </nav>
    <article class="book"><div class="introTag">{label}</div>{text}
    <a href="#top" class="helpLink">{top} ↑</a></article></main>"""


def main():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    (OUTPUT / "version.txt").write_text(VERSION, encoding="utf-8")
    resources = read(ROOT / "assets/manga.rc")
    if f'VALUE "ProductVersion", "{VERSION}"' not in resources:
        raise ValueError("The version in assets/manga.rc must match Cargo.toml")
    resources = resources.replace('"Manga.exe"', '"GuiaManga.exe"')
    resources = resources.replace('"Manga - Salas e gameplay"', '"Guia do Manga"')
    (OUTPUT / "guia.rc").write_text(resources, encoding="ascii", newline="\n")
    page("/", "Guia para Windows", read(GUIDE / "index.html"), "inicio")
    page("/pacotes", "Arquivos desta versão", read(GUIDE / "pacotes.html"), "inicio")
    page("/metricas", "Métricas das chamadas", read(GUIDE / "metricas.html"), "metricas")
    for route, file, name, title in [
        ("/p2p", "primeiros-servidores.md", "tutorial", "Seu primeiro servidor P2P"),
        ("/medicoes", "metricas.md", "medicoes", "Como medir as partidas"),
        ("/testes", "validacao.md", "testes", "Validação técnica"),
    ]:
        contents = {}
        article = chapter(LOCALIZED / file, name, contents)
        if route == "/p2p":
            contents["relay"] = "Relay próprio"
            article += chapter(LOCALIZED / "relay.md", "relay")
        page(route, title, book(article, contents, False), "documento")
    chapters = []
    contents = {}
    for filename, title in CHAPTERS.items():
        key = "overview" if filename == "README" else filename
        contents[key] = title
        chapters.append(chapter(DOCS / "protocol" / (filename + ".md"), key))
    for key, file, title in [
        ("network-privacy","docs/network-privacy.md","Network privacy"),
        ("local-privacy","docs/local-privacy.md","Desktop data and recovery"),
        ("rust", "mesh/README.md", "Rust libraries"),
        ("python", "examples/python/README.md", "Python reference client"),
        ("private-relay", "mesh/relay/README.md", "Self-hosting"),
        ("network-lab", "tests/network-lab/README.md", "Network lab"),
    ]:
        contents[key] = title
        chapters.append(chapter(ROOT / file, key))
    page("/protocol", "dTalk · Draft 2", book("".join(chapters), contents, True),
         "documento", True)


if __name__ == "__main__":
    main()

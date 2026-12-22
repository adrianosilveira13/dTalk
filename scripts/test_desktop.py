#!/usr/bin/env python3
"""Run Manga's debug UI on a desktop with temporary profiles and loopback peers.

Build with cargo build --locked --bin moxim first. The scenarios use synthetic
input, microphones, users and messages. Use a desktop session with working
graphics and audio, e.g. a nested compositor and a test PipeWire server.
The attachment preview test needs FFmpeg with the options from scripts/ffmpeg_windows.sh
or scripts/ffmpeg_macos.sh next to the app or on PATH.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import wave
import zipfile
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]
CLIENT = "moxim.exe" if os.name == "nt" else "moxim"
LANGUAGES = ("pt-BR", "en", "es", "fr", "zh-Hans", "ja")
LOOPBACK = {
    "action": {"Create": {"name": "Orbit Club", "icon": 1, "policy": "isolated",
                           "channels": [
                               {"name": "general", "kind": "text", "id": 2, "icon": 0, "generation": 45},
                               {"name": "Gameplay", "kind": "voice", "id": 3, "icon": 2, "generation": 46},
                               {"name": "Lounge", "kind": "voice", "id": 4, "icon": 3, "generation": 47},
                           ]}},
    "profile": {"name": "Alex", "avatar": 0},
    "local": {"ip": "127.0.0.1", "port": 0},
    "choices": {"metrics": False},
}


class Session:
    def __init__(self, args, root):
        self.args = args
        data = root / "Library/Application Support" if sys.platform == "darwin" else root
        self.profile = data / "MoximStudio-QA"
        self.profile.mkdir(parents=True)
        self.env = dict(os.environ, LOCALAPPDATA=str(root), XDG_DATA_HOME=str(root))
        if sys.platform == "darwin":
            self.env["HOME"] = str(root)
        self.rows = {}
        self.checks = 0

    def run(self, scenario, *, room=False, save=False, restore=False, extra=()):
        cmd = [self.args.executable, "--qa", "--qa-no-route", f"--test=p2p-{scenario}", *extra]
        if sys.platform == "darwin":
            cmd.append("--qa-state-only")
        cmd.append("--qa-keep-language" if restore else "--qa-lang=" + self.args.lang)
        if room:
            cmd.append("--p2p")
        if save:
            cmd.append("--qa-save-media")
        path = self.profile / "navigation.jsonl"
        path.unlink(missing_ok=True)
        timeout_file = self.profile / "qa-timeout"
        timeout_file.unlink(missing_ok=True)
        print(f"Playing {scenario} ...", flush=True)
        timeout = 90
        if scenario == "dock":
            timeout += 2 * min(3600, max(2, int(self.env.get("MOXIM_QA_MINIMIZED", "2"))))
        subprocess.run(cmd, cwd=self.args.executable.parent, env=self.env,
                       input=json.dumps(LOOPBACK).encode() if room else b"",
                       timeout=timeout, check=True)
        if timeout_file.exists():
            condition = timeout_file.read_text(encoding="utf-8").strip()
            raise AssertionError(f"{scenario} timed out waiting for {condition}")
        self.rows = {}
        for line in path.read_text(encoding="utf-8").splitlines():
            state = json.loads(line)
            tag = state["tag"]
            if tag in self.rows:
                raise AssertionError(f"Duplicate observation {tag}")
            self.rows[tag] = state

    def expect(self, tag, **values):
        if tag not in self.rows:
            raise AssertionError(f"Missing {tag}")
        row = self.rows[tag]
        for key, expected in values.items():
            if key not in row or row[key] != expected or type(row[key]) is not type(expected):
                raise AssertionError(f"{tag}.{key} expected {expected!r}, received {row.get(key)!r}")
            self.checks += 1


def controls(s):
    s.run("controls",room=True)
    s.expect("servers", modal=False, voices=1)
    s.expect("actions", modal=True, voices=1)
    s.expect("audio", modal=True, voices=1, isolation=True)
    s.expect("closed", modal=False, voices=1)
    s.expect("again", modal=True, voices=1, inputVolume=80, voiceVolume=50, gameVolume=25, isolation=False)
    s.expect("preferences", modal=True, voices=1, settings="mic")


def dock(s):
    s.run("dock", room=True)
    s.expect("dock-before", connected=1, voices=1, memberCount=3)
    s.expect("dock-members", connected=1, voices=1, memberCount=3, membersOpen=True)
    s.expect("dock-channels", connected=1, voices=1, memberCount=3, membersOpen=False)


def navigation(session):
    s = session
    s.run("welcome", extra=["--qa-onboarding"])
    for n in range(1, 7):
        s.expect(f"welcome-{n}", tour=True, tourStep=n, language=s.args.lang, connected=0)
    s.expect("welcome-after", tour=False, tourStep=None, selected=False)
    s.run("glass", room=True)
    s.expect("glass-first", selected=True, roomCount=3, voices=0)
    s.expect("glass-group", connected=1, memberCount=3, membersOpen=False, chatOpen=True, dockFits=True)
    s.expect("glass-members", membersOpen=True, chatOpen=True, memberCount=3)
    s.expect("glass-person", modal=True, membersOpen=True)
    s.expect("glass-text", membersOpen=False, voices=1)
    s.expect("glass-board", modal=True, voices=1, board="library", boardSidebar=False)
    s.expect("glass-compact", chatOpen=False, dockFits=True)
    s.expect("glass-small-chat", chatOpen=True, dockFits=True)
    s.expect("glass-home-call", selected=False, connected=1, voices=1)
    s.expect("glass-return", selected=True, mics=1, dockFits=True)
    for screen in ("board", "add", "back", "members", "resized", "text"):
        tag = f"glass-side-{screen}"
        s.expect(tag, modal=True, voices=1, mics=1, boardSidebar=True,
                 membersOpen=screen in ("members", "resized"),
                 board="form" if screen == "add" else "library")
        panel = s.rows[tag]
        if abs(panel["boardSideGap"] - 22) > 1 or abs(panel["boardSideOffset"]) > 1:
            raise AssertionError(f"Soundboard moved away from the sidebar in {tag}")
    for screen in ("input", "output", "output-enter"):
        s.expect(f"glass-{screen}", quickAudio=screen.split("-")[0], voices=1, mics=1,
                 deaf=False, modal=False)
    s.run("actions", room=True)
    s.expect("actions-thread", messages=1, roomCount=3)
    s.expect("actions-search", searching=True)
    s.expect("actions-edit", editing=True)
    s.expect("actions-emoji", editing=True, modal=False, chatCard=True, cardInside=True)
    s.expect("actions-edited", editing=False, messages=1)
    s.expect("actions-delete-message", modal=True, messages=1)
    s.expect("actions-kept", modal=False, messages=1)
    s.expect("actions-erased", messages=0)
    s.expect("actions-channel", roomCount=4)
    s.expect("actions-delete-channel", roomCount=4, modal=True)
    s.expect("actions-removed", roomCount=3, modal=False)
    s.expect("actions-text-members", membersOpen=True)


def trust(s):
    s.run("trust", room=True)
    s.expect("device-list", privacy="devices", memberCount=3)
    s.expect("device-code", privacy="check", verified=0)
    s.expect("device-trusted", verified=1, blocked=0)
    s.expect("device-blocked", verified=0, blocked=1)
    s.expect("privacy-isolated", relayOnly=False, privacy="route")
    s.run("identity-change", room=True)
    s.expect("contact-paused", identityChanges=1, verified=0)
    s.expect("contact-alert", privacy="alert", identityChanges=1)
    s.expect("contact-rejected", identityChanges=1, verified=0)
    s.expect("contact-check", privacy="check", identityChanges=1)
    s.expect("contact-accepted", identityChanges=0, verified=1, blocked=0)
    s.run("privacy", extra=["--size=930x610"])
    for name, screen in (("center", "center"), ("protection", "protection"), ("relay", "route"),
                         ("local", "local"), ("recovery", "recovery"), ("backup", "backup-error"),
                         ("restore", "restore")):
        s.expect("privacy-" + name, settings="privacy", privacy=screen)
    s.expect("privacy-relay", relayOnly=True)
    s.expect("themes-green", theme=3, reducedMotion=True)
    s.expect("languages-ja", language="ja")
    s.expect("languages-en", language="en")
    s.expect("home-green", theme=3, language="en", modal=False)


def appearance(s):
    s.run("themes", room=True, save=True)
    for i, color in enumerate(("violet", "ocean", "ice", "emerald", "sun", "ruby", "sakura", "graphite")):
        s.expect("theme-" + color, settings="appearance", theme=i, voices=1, connected=1)
    s.expect("call-graphite", theme=7, reducedMotion=True, voices=1)
    s.expect("home-graphite", theme=7, reducedMotion=True, selected=False, voices=1)
    s.run("theme-reset", restore=True, save=True)
    s.expect("theme-restored", language=s.args.lang, theme=7, reducedMotion=True)
    s.expect("theme-reset", theme=0, reducedMotion=False)
    s.run("profile-read", restore=True, save=True)
    s.expect("profile-read", language=s.args.lang, theme=0, reducedMotion=False)
    if (s.profile / "perfil.json").exists() or not (s.profile / "perfil.mgp").is_file():
        raise AssertionError("Expected only the protected profile")


def sidebar(s):
    s.run("board-sidebar", room=True)
    for tag, side, active, paused in [
        ("library", True, 0, 0),
        ("preview", True, 0, 0),
        ("overlap", True, 1, 0),
        ("reopened", False, 1, 0),
        ("paused", False, 0, 1),
        ("held", True, 0, 1),
        ("resumed", True, 1, 0),
    ]:
        plays = 0 if tag in ("library", "preview") else 6
        s.expect("side-" + tag, board="library", boardSidebar=side, soundLocal=11,
                 soundLive=active, soundOwn=int(plays>0), soundHeld=paused, triggers=plays,
                 soundAdjusting=tag == "preview", voices=1)


def hub_switch(s):
    with zipfile.ZipFile(s.profile / "Manga-hub.zip", "w") as archive:
        archive.writestr("Local.txt", "South")
    s.run("hub-switch")
    for tag, active, count in [("south", 2, 1), ("north", 1, 0), ("back", 2, 1)]:
        s.expect("hub-" + tag, active=active, hubOpen=True, hubFiles=count, hubSeed=count,
                 hubOwned=count, hubLinks=0, connected=2, voices=1, calling=1)
    s.expect("hub-north", hubTab="files")
    s.expect("hub-back", hubTab="mine")
    s.expect("hub-closed", hubOpen=False, active=2, connected=2, voices=1, calling=1)


def package_samples(s):
    folder = s.profile / "Circuito do Vale"
    for part in ("Etapa 1", "Treino"):
        (folder / part).mkdir(parents=True)
        (folder / part / "Pista.txt").write_text(part, encoding="utf-8")
    (folder / ".local").write_text("hidden", encoding="utf-8")
    for name in ("Guia.txt", "Notas.txt"):
        (s.profile / name).write_text(name, encoding="utf-8")


def private_samples(profile):
    (profile / "Notas.txt").write_bytes(b"Notas da volta de treino.\n" * 430000)
    for filename in ("Tabela.csv", "Resumo.md"):
        (profile / "Circuito do Vale" / "Treino" / filename).write_bytes(b"Exemplo")


def private_files(s):
    package_samples(s)
    private_samples(s.profile)
    s.run("private-files", room=True)
    for tag in s.rows:
        s.expect(tag, connected=1, voices=1, hubPublicFiles=0)
    s.expect("pv-card", direct=True, privateMessages=1, hubOpen=False)
    for tag in ("details", "selection", "destination", "progress", "completed", "seeding",
                "stopped", "compose", "content", "review", "sent", "catalog"):
        s.expect("pv-" + tag, hubOpen=True, hubPrivate=True, hubLinks=1)
    s.expect("pv-progress", hubTransfer="Downloading", hubAfter=True)
    s.expect("pv-completed", hubTransfer="Complete", hubBytes=11520044, hubAfter=True, hubSeed=1)
    s.expect("pv-stopped", hubSeed=0, hubAfter=False)
    s.expect("pv-sent", hubOwned=6, hubSeed=6, hubPackages=2)
    s.expect("pv-both", direct=True, privateMessages=2, hubOpen=False)
    s.expect("pv-catalog", hubPublications=2, hubFiles=8)
    s.expect("pv-clipboard", modal=True, direct=True)
    s.expect("pv-paste-draft", hubOpen=True, hubPrivate=True, hubModal="pkg-create")
    s.expect("pv-paste-sent", hubOwned=7, hubSeed=7, hubPackages=3)
    s.expect("pv-withdraw", hubPrivate=True, hubModal="pkg-confirm")
    s.expect("pv-withdrawn", hubOpen=False, hubOwned=6, hubSeed=6, hubPackages=2)
    if (s.profile / "Manga.txt").stat().st_size != 10 * 1024 * 1024 + 1:
        raise AssertionError("Large clipboard text not saved in full")
    s.expect("pv-drop", hubPrivate=True, hubModal="pkg-create", hubDraftFiles=4)
    s.expect("pv-drop-contents", hubPrivate=True, hubModal="pkg-content", hubDraftFiles=5)
    s.expect("pv-public", hubOpen=True, hubPrivate=False, hubPublications=0, hubSeed=0)
    copies = [p for p in (s.profile / "Disk").rglob("*") if p.is_file()]
    if len(copies) != 1 or copies[0].name != "Horizonte.wav" or copies[0].stat().st_size != 11520044:
        raise AssertionError("The private download should contain only the selected recording")
    s.checks += 1


def packages(s):
    package_samples(s)
    s.run("packages", room=True)
    for tag in s.rows:
        s.expect(tag, connected=1, voices=1, hubLinks=2)
    s.expect("pkg-catalog", hubOpen=True, hubFiles=12, hubPublications=6, hubPackages=2)
    for tag, modal in (("draft", "create"), ("content", "content"), ("review", "review"),
                       ("back-content", "content"), ("details", "details"), ("edit", "edit"),
                       ("sources", "sources"), ("select", "select"), ("filter", "select"),
                       ("space", "destination"), ("missing", "destination"),
                       ("more", "select"), ("priority", "progress"), ("sharing", "sharing"),
                       ("withdraw", "confirm"), ("stop", "confirm"), ("cancel", "confirm")):
        s.expect("pkg-" + tag, modal=True, hubModal="pkg-" + modal)
    s.expect("pkg-published", hubTab="mine", hubPackages=3, hubOwned=3, hubSeed=3)
    s.expect("pkg-own-partial", hubSeed=2)
    s.expect("pkg-stopped", hubSeed=0)
    s.expect("pkg-progress", hubTab="downloads", hubOwned=0, hubAfter=True)
    s.expect("pkg-completed", hubSeed=2)
    s.expect("pkg-partial", hubTab="mine", hubSeed=2)
    s.expect("pkg-one-stopped", hubSeed=1)
    s.expect("pkg-complete", hubSeed=4)
    s.expect("pkg-available-done", hubSeed=7)
    s.expect("pkg-waiting", hubSeed=7, hubTab="downloads")
    s.expect("pkg-resumed", hubSeed=8, hubTab="downloads")
    s.expect("pkg-narrow", hubOpen=True, hubTab="files")
    s.expect("pkg-drop", hubPrivate=False, hubModal="pkg-create", hubDraftFiles=2)
    s.expect("pkg-drop-contents", hubPrivate=False, hubModal="pkg-content", hubDraftFiles=3)
    s.expect("pkg-chat", hubOpen=False, modal=False)
    disk = s.profile / "Disk"
    copies = [p for p in disk.rglob("*") if p.is_file()]
    if len(copies) != 8 or any(p.name.endswith(".part") for p in copies):
        raise AssertionError("Unselected or incomplete package file")
    tracks = list(disk.rglob("*Travessia*.wav"))
    if len(tracks) != 2 or len({p.stat().st_size for p in tracks}) != 2:
        raise AssertionError("A resumed track must keep both differently sized copies")
    s.checks += 2


def hub(s):
    # Providers use a real isolated hub. Only their pace and the initial
    # free-space reading are controlled so the UI can exercise both states.
    original = s.profile / "Manga-hub.zip"
    with zipfile.ZipFile(original, "w") as archive:
        archive.writestr("Teste.txt", "Manga")
    before = original.read_bytes()
    s.run("hub", room=True)
    s.expect("hub-empty", hubOpen=True, hubFiles=0, hubTab="files")
    for t in ("catalog", "search", "sources", "publish", "published", "stop",
              "stopped", "withdraw", "withdrawn", "space", "download", "auto-seed",
              "progress", "provider-progress", "paused", "resume", "cancel",
              "cancelled", "no-seed", "join", "wait", "returned", "done",
              "reseed", "off", "narrow"):
        s.expect("hub-" + t, hubOpen=True, hubLinks=2, connected=1, voices=1)
    for t, name in {"sources": "sources", "publish": "publish", "stop": "stop",
                    "withdraw": "withdraw", "space": "download", "download": "download",
                    "provider-progress": "sources", "cancel": "cancel",
                    "no-seed": "sources", "join": "download"}.items():
        s.expect("hub-" + t, modal=True, hubModal="hub-" + name)
    s.expect("hub-catalog", hubFiles=4, hubOwned=0)
    s.expect("hub-published", hubTab="mine", hubSeed=1, hubOwned=1, hubFiles=5)
    s.expect("hub-stopped", hubSeed=0, hubOwned=1, hubFiles=5)
    s.expect("hub-withdrawn", hubSeed=0, hubOwned=0, hubFiles=4)
    s.expect("hub-space", hubHasSpace=False, hubAutoSeed=True)
    s.expect("hub-download", hubHasSpace=True, hubAutoSeed=True)
    s.expect("hub-auto-seed", hubAutoSeed=True)
    s.expect("hub-progress", hubTab="downloads", hubTransfer="Downloading", hubAfter=True)
    s.expect("hub-paused", hubTransfer="Paused")
    s.expect("hub-resume", hubTransfer="Downloading")
    s.expect("hub-cancelled", hubTransfer=None, hubBytes=None)
    s.expect("hub-join", hubAutoSeed=True)
    s.expect("hub-wait", hubTransfer="Waiting", hubBytes=0, hubSeed=0)
    s.expect("hub-returned", hubTransfer="Downloading", hubReturned=True)
    s.expect("hub-done", hubTransfer="Complete", hubBytes=1536044, hubAfter=True, hubSeed=1)
    s.expect("hub-reseed", hubSeed=1, hubAfter=True)
    s.expect("hub-off", hubSeed=0, hubAfter=False)
    s.expect("hub-chat", hubOpen=False, modal=False, connected=1, voices=1)
    if not 0 < s.rows["hub-paused"]["hubBytes"] <= s.rows["hub-resume"]["hubBytes"]:
        raise AssertionError("Resuming lost previously verified pieces")
    downloaded = s.profile / "Disk" / "Sinais da partida.wav"
    with wave.open(str(downloaded), "rb") as wav:
        if wav.getnframes() != 16 * 48000:
            raise AssertionError("Unexpected WAV payload")
    if list(downloaded.parent.iterdir()) != [downloaded] or original.read_bytes() != before:
        raise AssertionError("Unexpected upload or partial file change")
    s.checks += 3


def trim(s):
    # Exceed both the one-minute effect limit and the importer's PCM cache.
    original = s.profile / "qa-sound.wav"
    with wave.open(str(original), "wb") as wav:
        wav.setparams((1, 2, 48000, 0, "NONE", "not compressed"))
        for _ in range(105):
            wav.writeframesraw(bytes(96000))
    before = original.read_bytes()
    s.run("board-trim", room=True, extra=["--size=930x610"])
    for tag, start, end, zoom in [
        ("source", 0, 60000, False),
        ("drag", 26250, 60000, False),
        ("reset", 0, 60000, False),
        ("tail", 45000, 105000, False),
        ("selection", 72250, 74750, True),
        ("private", 72250, 74750, True),
    ]:
        s.expect("trim-" + tag, board="form", trimFromMs=start, trimToMs=end,
                 trimFrames=(end - start) * 48, trimReady=True, trimZoom=zoom,
                 soundError=False, soundCount=0, soundLive=0, triggers=0)
    for tag in ("trim-added", "trim-playback"):
        s.expect(tag, board="library", soundCount=1, soundOwner=True, soundFrames=120000,
                 soundAdjusting=True, soundLive=0, triggers=0)
    for tag in ("trim-private", "trim-playback"):
        if not 0 < s.rows[tag]["soundPosition"] <= 120000:
            raise AssertionError(f"Unexpected preview position at {tag}")
        s.checks += 1
    s.expect("trim-library", board="library", soundAdjusting=False, soundCount=1, triggers=0)
    if original.read_bytes() != before:
        raise AssertionError("Trimming changed the source recording")
    s.checks += 1


def server_photo(s):
    (s.profile / "qa-photo.png").write_bytes((ROOT / "assets" / "manga.png").read_bytes())
    s.run("server-photo", room=True, save=True)
    s.expect("server-photo-picker", owner=True, modal=True, serverIcon=1, serverPhoto=False)
    s.expect("server-photo-crop", crop=True, cropError=False, serverDraft=False, serverPhoto=False)
    for tag in ("preview", "kept"):
        s.expect("server-photo-" + tag, crop=False, serverDraft=True, serverPhoto=False, savedServerPhoto=False)
    s.expect("server-photo-cancelled", modal=False, serverPhoto=False, savedServerPhoto=False)
    for tag in ("shared", "renamed"):
        s.expect("server-photo-" + tag, modal=False, serverPhoto=True, savedServerPhoto=True,
                 serverMatches=True, serverRenamed=tag == "renamed")
    s.expect("server-photo-list", selected=False, savedServerPhoto=True)
    (s.profile / "qa-photo.png").write_bytes(b"invalid-image")
    s.run("server-photo-saved", save=True, extra=["--size=930x610"])
    for tag in ("closed", "options"):
        s.expect("server-photo-" + tag, saved=1, connected=0, savedServerPhoto=True, serverRenamed=True)
    s.expect("server-photo-options", modal=True)
    s.expect("server-photo-reopened", owner=True, serverPhoto=True, serverMatches=True)
    s.expect("server-photo-adjust", crop=True, cropError=False, serverDraft=True)
    s.expect("server-photo-invalid", crop=True, cropError=True, serverDraft=True, serverPhoto=True)
    for tag in ("removed", "switch", "reselected"):
        s.expect("server-photo-" + tag, crop=False, serverPhoto=True, serverMatches=True,
                 serverDraft=tag == "reselected")
    s.expect("server-photo-unchanged", modal=False, serverPhoto=True, serverMatches=True)
    for index in range(8):
        s.expect(f"server-symbol-{index}", modal=False, serverIcon=index, serverPhoto=False,
                 savedServerIcon=index, savedServerPhoto=False, serverMatches=True)
    s.run("server-symbol-saved", save=True)
    s.expect("server-symbol-saved", saved=1, connected=0, savedServerIcon=7,
             savedServerPhoto=False, serverRenamed=True)


def _chat_details(s):
    s.run("chat-details", room=True)
    s.expect("details-people", direct=False, details=1, detailResults=3, messages=4)
    s.expect("details-files", details=2, detailResults=1, pictures=1)
    s.expect("details-picture", modal=True, details=2, pictures=1)
    s.expect("details-links", modal=False, details=3, detailResults=1)
    s.expect("details-confirm", modal=True, details=3, webLinkReview=True)
    s.expect("details-miss", modal=False, details=3, detailResults=0, draftChars=0)
    s.expect("details-private", direct=True, details=0, draftChars=0)
    s.expect("details-two", direct=True, details=1, detailResults=2, modal=False)
    s.expect("details-narrow", direct=True, details=1, detailResults=2, modal=True)
    s.expect("details-closed", direct=True, details=0, modal=False, voiceRoom=3)
    s.expect("details-protected", direct=True, modal=True, found=0, includePrivate=False)
    s.expect("details-public", direct=True, modal=True, found=1, includePrivate=False)


def _chat_panes(s):
    s.run("chat-panes", room=True)
    s.expect("pane-highlight", draftChars=12, threadSplit=False, messages=2)
    s.expect("pane-reply", threadSplit=True, replying=True, chatFilter="topic", draftChars=19)
    s.expect("pane-nested", threadSplit=True, chatReplies=2, messages=4, draftChars=0)
    s.expect("pane-discussion", threadSplit=True, chatReplies=2, messages=4, draftChars=10)
    s.expect("pane-main", threadSplit=True, chatFilter="all", draftChars=12)
    s.expect("pane-resumed", threadSplit=True, chatFilter="topic", draftChars=10)
    for name in ("pane-emoji", "pane-menu", "pane-call-emoji", "pane-call-add"):
        s.expect(name, modal=False, chatCard=True, cardInside=True)
    for name in ("pane-call-emoji", "pane-call-add", "pane-call-reply"):
        s.expect(name, voices=1, people=3, chatOpen=True, voiceRoom=3, chatRoom=3)
    s.expect("pane-closed", threadSplit=False, chatFilter="all", draftChars=12)
    s.expect("pane-reopened", threadSplit=True, chatFilter="topic", chatReplies=2, draftChars=10)
    s.expect("pane-dismissed", chatCard=False, modal=False, chatOpen=True)
    s.expect("pane-call-reply", threadSplit=False, replying=True, chatFilter="topic")


def _chat_note(s):
    s.run("chat-note", room=True)
    s.expect("note-recording", voiceNote=True, messages=2)
    s.expect("note-cancelled", voiceNote=False, draftFiles=0, messages=2)
    s.expect("note-again", voiceNote=True, messages=2)
    s.expect("note-draft", voiceNote=False, draftFiles=1, messages=2, audioPlaying=False)
    s.expect("note-preview", audioReady=True, audioPlaying=True, draftFiles=1, messages=2)
    s.expect("note-sent", draftFiles=0, messages=3, files=1, audioReady=False)
    s.expect("note-search", searching=True, chatResults=1)
    s.expect("note-private", direct=True, voiceNote=True)
    s.expect("note-switched", direct=False, voiceNote=False, draftFiles=0)
    s.expect("note-returned", direct=True, voiceNote=False, draftFiles=0, files=0)


def _chat_delivery(s):
    # Reopen the only server in a separate profile, with both guests offline.
    with TemporaryDirectory(prefix="manga-groups-") as tmp:
        g = Session(s.args, Path(tmp))
        g.run("chat-group", room=True)
        g.expect("group-selected", modal=True, privateGroup=False)
        g.expect("group-open", privateGroup=True, chatConnected=True, privateMessages=0, favoriteChat=True)
        g.expect("group-saved", privateGroup=True, privateMessages=3, chatReplies=1, savedMessages=1)
        g.expect("group-details", privateGroup=True, modal=True)
        g.expect("group-picture", privateMessages=4, pictures=1, customGroupName=True)
        g.expect("group-partial", privateGroup=True, chatConnected=True, waitingDelivery=1, partialDelivery=1,
                 privateMessages=5, draftChars=0, keptFiles=1)
        g.expect("group-offline", privateGroup=True, chatConnected=True, protectionFailures=0,
                 waitingDelivery=2, partialDelivery=1, privateMessages=6,
                 draftChars=0, pictures=1, savedMessages=1, keptFiles=1)
        g.expect("group-offline-people", privateGroup=True, details=1, detailResults=3, modal=True)
        g.expect("group-offline-files", privateGroup=True, details=2, detailResults=1, modal=True)
        g.expect("group-offline-jump", privateGroup=True, draftChars=0, details=0, modal=False)
        if len(list(g.profile.rglob("*-g-*.mga"))) != 1:
            raise AssertionError("Expected one protected attachment")
        deliveries = list(g.profile.rglob("*-q-*.mgc"))
        if len(deliveries) != 1 or b"Primeira volta" in deliveries[0].read_bytes():
            raise AssertionError("Expected a separate protected copy of the group delivery queue")
        g.run("reopen-group")
        g.expect("group-reopen", privateGroup=True, customGroupName=True, chatConnected=True, waitingDelivery=2, partialDelivery=1, privateMessages=6,
                 chatReplies=1, pictures=0, savedMessages=1, draftChars=0, keptFiles=1, favoriteChat=True)
        g.expect("group-restored-file", fileBusy=False, pictures=1, keptFiles=1, chatConnected=True, waitingDelivery=2, partialDelivery=1)
        g.expect("group-file-removed", fileBusy=False, keptFiles=0, pictures=0, privateMessages=6)
        g.expect("group-confirm", modal=True, privateGroup=True, privateMessages=6)
        g.expect("group-erased", modal=False, customGroupName=False, privateGroup=False, privateMessages=0,
                 localMessages=0, savedMessages=0, favoriteChat=False)
        if any(g.profile.rglob("*-g-*.mgc")) or any(g.profile.rglob("*-g-*.mga")) or any(g.profile.rglob("*-q-*.mgc")):
            raise AssertionError("A private group archive survived deletion")
        s.checks += g.checks + 2


def delivery(s):
    """Focused checks for changes to private delivery and chat controls in 2.4."""
    _chat_details(s)
    _chat_panes(s)
    _chat_note(s)
    _chat_delivery(s)


def chat(s):
    s.run("chat", room=True)
    s.expect("chat-new", memberCount=3, voices=1, messages=2, direct=False)
    s.expect("chat-reply", replying=True, threadDraft=True, messages=2)
    s.expect("chat-saved", chatFilter="saved", savedMessages=1, chatReplies=1)
    s.expect("chat-pinned", chatFilter="pinned", pinnedMessages=1, savedMessages=1)
    s.expect("chat-inline-edit", editing=True, threadDraft=True)
    s.expect("chat-search", searching=True, chatResults=1, chatEdited=1)
    s.expect("chat-jump", searching=False, chatJump=True)
    s.expect("chat-completion", suggesting=True)
    s.expect("chat-topic", chatReplies=2, chatFilter="topic")
    s.expect("chat-poll-form", modal=True)
    s.expect("chat-voted", chatPolls=1, chatVotes=1, chatAway=False)
    s.expect("chat-remote-file", messages=7, files=0, pictures=0, chatAway=False)
    s.expect("chat-image", files=1, pictures=1, fileBusy=False)
    s.expect("chat-zoom", modal=True, pictures=1)
    s.expect("chat-draft-file", direct=True, threadDraft=True, draftFile=True, files=0)
    s.expect("chat-dm-spoiler", direct=True, privateMessages=2, pictures=1, draftFile=False, revealed=0)
    s.expect("chat-dm-image", revealed=1)
    s.expect("chat-kept", offline=2, privateMessages=2, localMessages=3, savedMessages=1,
             mutedChat=True, timedMute=True, pinnedMessages=0, threadDraft=True, voices=1)
    vault = s.profile / "Conversas"
    def copies():
        return {p.name: p.read_bytes() for p in vault.glob("*.mgc")}
    before = copies()
    assert len(before) == 3, "Two private histories and one local channel index"
    for sealed in before.values():
        for text in (b"Uma surpresa", b"Oi, Alex", b"manga://file/", b"Floresta", b"Rascunho local"):
            if text in sealed:
                raise AssertionError("Clear text in a protected conversation")
    s.run("reopen-chat")
    s.expect("restored-unread", privateUnread=1, localMessages=3)
    s.expect("restored-private", privateMessages=2, localMessages=3, savedMessages=1, mutedChat=True, timedMute=True,
             draftFile=False, pictures=0, files=0, revealed=0, threadDraft=False)
    s.expect("restored-search", searching=True, chatResults=1)
    s.expect("restored-confirm", modal=True, privateMessages=2)
    s.expect("restored-cancelled", modal=False, privateMessages=2)
    s.expect("restored-cleared", modal=False, privateMessages=0, savedMessages=0,
             localMessages=1, mutedChat=False)
    s.expect("restored-no-undo", threadDraft=False, privateMessages=0, localMessages=1)
    after = copies()
    if len(after) != 2 or not after.items() <= before.items():
        raise AssertionError("Expected exactly one local copy to be erased")
    s.run("erased-chat")
    s.expect("remaining-private", privateMessages=1, localMessages=1, savedMessages=0,
             mutedChat=False, privateUnread=0)
    s.expect("erased-absent", localMessages=1, privateMessages=1, matches=1)
    s.expect("private-confirm-all", localMessages=1)
    s.expect("private-cancel-all", localMessages=1)
    s.expect("private-cleared-all", localMessages=0)
    s.expect("private-closed", localMessages=0, privateMessages=0)
    remaining = copies()
    if len(remaining) != 1 or not remaining.items() <= after.items() or "-c-" not in next(iter(remaining)):
        raise AssertionError("Only the local channel index should remain")

    s.run("chat-forward", room=True)
    s.expect("forward-four", modal=True, forwardTargets=4, direct=True, localMessages=1, messages=2)
    s.expect("forward-review", modal=True, forwardTargets=2, direct=True, privateMessages=1, messages=2)
    s.expect("forward-sent", modal=False, direct=True, privateMessages=1, localMessages=1)
    s.expect("forward-first", chatRoom=2, chatForward=1, messages=3, pictures=1, files=1)
    s.expect("forward-second", chatRoom=4, chatForward=1, messages=1, pictures=1, files=1)
    s.expect("forward-removed", chatRoom=3, voiceRoom=3, messages=0, localMessages=1)

    _chat_details(s)

    s.run("chat-web", room=True)
    s.expect("web-title", draftChars=50, messages=2)
    s.expect("web-ready", messages=3, draftChars=0, modal=False)
    s.expect("web-review", modal=True, webLinkReview=True)
    s.expect("web-plain", modal=False, draftChars=32, messages=3)

    s.run("chat-spoilers", room=True)
    s.expect("spoilers-closed", messages=3, openSpoilers=0, openFileSpoilers=0)
    s.expect("spoilers-last", openSpoilers=1, openFileSpoilers=0)
    s.expect("spoilers-both", openSpoilers=2, openFileSpoilers=0)
    s.expect("spoilers-file", openSpoilers=3, openFileSpoilers=1)
    s.expect("spoilers-edited", chatEdited=1, openSpoilers=0, openFileSpoilers=0)

    s.run("chat-travel", room=True)
    s.expect("travel-topic", chatRoom=2, voiceRoom=3, chatFilter="topic", draftChars=7)
    s.expect("travel-private", direct=True, privateMessages=1, draftChars=10)
    s.expect("travel-other", direct=False, chatRoom=4, voiceRoom=3, chatExpanded=True, draftChars=0)
    s.expect("travel-back", direct=True, privateMessages=1, draftChars=10)
    s.expect("travel-original", direct=False, chatRoom=2, chatFilter="topic", draftChars=7)
    s.expect("travel-parent", chatFilter="all", draftChars=5, voiceRoom=3)
    s.expect("travel-forward", chatFilter="topic", draftChars=7)
    s.expect("travel-direct", direct=True, draftChars=10)
    s.expect("travel-hidden", direct=False, chatFilter="topic", draftChars=7, hiddenChats=1)
    s.expect("travel-safe", direct=False, chatRoom=2, voiceRoom=3, hiddenChats=1)
    s.expect("travel-find", modal=True, found=2, includePrivate=False)

    s.run("chat-links", room=True)
    s.expect("link-preview", chatRoom=4, voiceRoom=3, chatExpanded=True, messages=1)
    s.expect("link-direct", chatRoom=2, voiceRoom=3, chatJump=True)
    s.expect("link-paste", modal=True, chatRoom=4, voiceRoom=3, found=1)
    s.expect("link-pasted", modal=False, chatRoom=2, voiceRoom=3, chatJump=True)
    s.expect("link-elsewhere", modal=False, chatRoom=2, voiceRoom=3, messages=3)
    s.run("chat-find", room=True)
    s.expect("find-all", found=3, includePrivate=False)
    s.expect("find-voice", found=1, chatRoom=2, voiceRoom=3)
    s.expect("find-browse", chatRoom=4, voiceRoom=3, chatExpanded=True, chatJump=True)
    s.expect("find-minimized", chatRoom=4, voiceRoom=3, chatExpanded=False)
    s.expect("find-quick", chatExpanded=True, found=1)
    s.expect("find-switched", chatRoom=2, voiceRoom=3, chatExpanded=False, messages=2)
    s.expect("find-default", searching=True, found=0, includePrivate=False)
    s.expect("find-opt-in", found=2, includePrivate=True)
    s.expect("find-dm", direct=True, privateMessages=1, chatJump=True, voiceRoom=3)
    s.expect("find-reopened", found=3, includePrivate=False)
    s.expect("find-mentions", found=1, includePrivate=False)
    s.expect("find-jump", chatRoom=2, voiceRoom=3, direct=False, chatJump=True)
    s.expect("next-unread", direct=True, privateUnread=0, voiceRoom=3)
    s.expect("private-options", modal=True, direct=True)
    s.expect("forward-warning", modal=True, direct=True, messages=2)
    s.expect("forward-public", modal=False, direct=False, messages=3, chatForward=1)
    s.expect("reminder-set", savedMessages=1, messageReminders=1)
    s.expect("manual-unread", roomUnread=1, manualUnread=True)
    s.expect("read-all", manualUnread=False, roomUnread=0, privateUnread=0)
    s.expect("cycle-voice", voiceRoom=3, chatRoom=4, chatExpanded=True, membersOpen=False)
    s.expect("sidebar-voice-chat", voiceRoom=3, chatRoom=4, chatExpanded=True, membersOpen=False)
    s.expect("react-emoji", modal=False, chatCard=True, cardInside=True, emojiChoices=96)
    s.expect("shared-pin", sharedPins=1, pinnedMessages=0, extraEmoji=1, chatVotes=1)
    s.expect("shared-pins", chatFilter="pinned", sharedPins=1, extraEmoji=1)
    s.expect("extra-direct", direct=True, extraEmoji=1, sharedPins=0, privateMessages=1)
    s.expect("draft-multiple", draftFiles=2, direct=True, fileBusy=False)
    s.expect("direct-multiple", privateMessages=3, draftFiles=0, pictures=2, files=2, threadDraft=False)

    _chat_panes(s)

    s.run("chat-topics", room=True)
    s.expect("topic-clean", chatFilter="topic", draftChars=0, draftFiles=0)
    s.expect("topic-typed", draftChars=39)
    s.expect("topic-reply", topicPosts=2, topicQuiet=1, chatFilter="topic", draftChars=0)
    s.expect("topic-parent", chatFilter="all", draftChars=16, draftFiles=1, chatJump=True)
    s.expect("topic-return", chatFilter="topic", draftChars=15, draftFiles=0)
    s.expect("topic-fresh", newTopics=1, topicPosts=3, draftFiles=1, draftChars=16)
    s.expect("topic-first", newTopics=0, chatFilter="topic", chatJump=True, draftChars=15)
    s.expect("topic-find", found=1)
    s.expect("topic-opened", chatFilter="topic", draftChars=15, draftFiles=0)
    s.expect("room-quiet", direct=True, roomUnread=0)
    s.expect("room-mention", direct=True, roomUnread=1)
    s.expect("room-remember", direct=False, mentionsOnly=True, draftFiles=1, draftChars=16)

    s.run("chat-unread", room=True)
    s.expect("pending-gathered", roomUnread=3, privateUnread=1, direct=True)
    s.expect("pending-all", found=4, includePrivate=True)
    s.expect("pending-public", found=3, includePrivate=False)
    s.expect("pending-one", roomUnread=2, privateUnread=1, newTopics=1, chatFilter="topic")
    s.expect("pending-rest", found=2, includePrivate=False)
    s.expect("pending-two", roomUnread=1, pendingChat=1, newTopics=0, chatFilter="topic")
    s.expect("pending-main", roomUnread=0, privateUnread=1, pendingChat=0, chatFilter="all")
    s.expect("pending-after-post", roomUnread=1, pendingChat=1, newTopics=1, chatFilter="all")
    s.expect("pending-end", privateUnread=0, roomUnread=0, pendingChat=0)

    s.run("chat-filters", room=True)
    s.expect("filter-content", modal=True, chatResults=2)
    s.expect("filter-negative", searching=True, modal=False, chatResults=1)
    s.expect("filter-people", modal=True)
    s.expect("filter-calendar", modal=True)
    s.expect("filter-date", modal=True)
    s.expect("filter-hits", searching=True, chatResults=1, modal=False)
    s.expect("filter-rooms", modal=True, includePrivate=False)
    s.expect("filter-lounge", found=1, includePrivate=False)
    s.expect("filter-arrival", modal=False, chatJump=True, chatRoom=4, voiceRoom=3)

    s.run("chat-text", room=True)
    s.expect("long-paste", modal=True, draftChars=9, draftFiles=0)
    s.expect("long-cancel", modal=False, draftChars=9, draftFiles=0)
    s.expect("long-attach", draftChars=9, draftFiles=1, messages=2)
    s.expect("long-posted", messages=3, files=1, draftChars=0)
    s.expect("long-read", modal=True, textLines=80, textHits=0)
    s.expect("long-finding", modal=True, textLines=80, textHits=8)
    s.expect("long-copy", modal=False, messages=3)

    s.run("chat-time", room=True)
    s.expect("stamp-invalid", modal=True, stampDraft=False, messages=2)
    s.expect("stamp-local", modal=True, draftChars=0)
    s.expect("stamp-draft", modal=False, stampDraft=True)
    s.expect("stamp-sent", stampDraft=False, messages=3)
    s.expect("stamp-reminder", modal=True, messageReminders=0)
    s.expect("stamp-saved", modal=False, savedMessages=1, messageReminders=1)
    s.expect("stamp-types", messages=4)

    s.run("chat-reading", room=True)
    s.expect("reading-shift", messages=2, draftChars=16)
    s.expect("reading-post", messages=3, multilinePosts=1)
    s.expect("reading-initial", settings="chat", chatFont=15, chatCompact=False, desktopAlerts=False)
    s.expect("reading-next", chatFont=23, chatGap=24, chatCompact=True, chatMultiline=True,
             hideTyping=True, smallEmoji=True, ignoreBroadcast=True, desktopAlerts=True)
    s.expect("reading-enter", messages=3, draftChars=16)
    s.expect("reading-result", messages=4, multilinePosts=2, draftChars=0)
    s.expect("reading-unread", desktopAlerts=True, desktopDot=True, desktopCandidates=1)
    s.expect("reading-cleared", desktopAlerts=True, desktopDot=False, desktopCandidates=1)
    s.expect("reading-narrow", chatFont=23, chatCompact=True)
    s.expect("reading-small", settings="chat", chatMultiline=True, hideTyping=True)
    s.expect("reading-reset", chatFont=15, chatGap=11, chatCompact=False, chatMultiline=False,
             hideTyping=False, smallEmoji=False, ignoreBroadcast=False, desktopAlerts=False)
    s.run("chat-lists", room=True)
    s.expect("listed-topics", listedTopics=1, newTopics=1)
    s.expect("listed-none", listedTopics=0)
    s.expect("listed-open", modal=False, chatFilter="topic", newTopics=0)
    s.expect("listed-muted", mutedTopics=1, topicPosts=2, newTopics=0)
    s.expect("listed-again", listedTopics=1, mutedTopics=1)
    s.expect("listed-resumed", newTopics=1, mutedTopics=0, topicPosts=3)
    s.expect("timed-options", modal=True)
    s.expect("muted-always", modal=False, mutedChat=True, timedMute=False)
    s.expect("muted-never", modal=False, mutedChat=False, timedMute=False)
    s.run("chat-attachments", room=True)
    s.expect("queue-one", modal=True, draftChars=23, galleryCount=1, galleryImage=1)
    s.expect("queue-invalid", modal=True, draftFiles=2, draftSample=0, messages=2)
    s.expect("queue-name", modal=True, draftSample=0)
    s.expect("queue-before", draftFiles=4, draftIndex=4, draftSample=2, draftHidden=3)
    s.expect("queue-dragged", draftFiles=4, draftIndex=4, draftSample=4, draftHidden=2)
    s.expect("queue-first", draftIndex=1, draftSample=1, draftHidden=3)
    s.expect("queue-view", modal=True, galleryCount=3, galleryImage=2, draftIndex=2)
    s.expect("queue-skip", modal=True, galleryCount=3, galleryImage=3, draftIndex=4)
    s.expect("queue-small", modal=False, draftFiles=4, draftSample=2, draftHidden=3)
    s.expect("queue-final", draftFiles=3, draftSample=1, draftIndex=1, draftHidden=3)
    s.expect("queue-sent", draftFiles=0, draftChars=0, pictures=3, messages=5, sampleFirst=True)
    s.expect("queue-side", voices=1, chatOpen=True, chatExpanded=False, draftFiles=4, draftIndex=2)
    s.expect("queue-side-name", modal=False, draftFiles=4, draftIndex=2, draftChars=71, messages=1)
    s.expect("queue-separate", voices=1, draftFiles=0, draftChars=0, messages=5)

    s.run("chat-gallery", room=True)
    s.expect("picture-before", pictures=3, messages=5, revealed=0)
    s.expect("picture-open", galleryImage=2, galleryCount=2, galleryZoom=100, galleryExpanded=False)
    s.expect("picture-large", galleryImage=2, galleryZoom=150, galleryExpanded=True)
    s.expect("picture-first", galleryImage=1, galleryZoom=100, galleryCount=2)
    s.expect("picture-last", galleryImage=2, galleryZoom=100, galleryExpanded=False)
    s.expect("picture-back", modal=False, revealed=0, pictures=3)
    s.run("chat-rows", room=True)
    s.expect("row-focus", focusedMessage=2, draftChars=8)
    s.expect("row-save", focusedMessage=1, savedMessages=1, pinnedMessages=1)
    s.expect("row-quote", focusedMessage=0, quotedChat=True)
    s.expect("row-edit", focusedMessage=0, editing=True, draftChars=14)
    s.expect("row-reply", focusedMessage=0, editing=False, replying=True)
    s.expect("row-reaction", focusedMessage=0, replying=False, modal=False, chatCard=True, cardInside=True)
    s.expect("row-result", focusedMessage=1, chatResults=1, modal=False)
    s.expect("row-jump", focusedMessage=0, chatJump=True, chatResults=3)
    s.run("chat-emoji", room=True)
    s.expect("emoji-animals", modal=False, chatCard=True, cardInside=True, emojiCategory=3, emojiChoices=154)
    s.expect("emoji-shades", modal=False, chatCard=True, cardInside=True, emojiTone=0)
    s.expect("emoji-gestures", emojiCategory=2, emojiChoices=157, emojiTone=4)
    s.expect("emoji-tone-insert", modal=False, emojiGesture=True)
    s.expect("emoji-complete", suggesting=True, messages=2)
    s.expect("emoji-text", draftChars=5, messages=2)
    s.expect("emoji-sent", emojiCombined=True, draftChars=0, messages=3)
    s.expect("emoji-recent", modal=False, chatCard=True, cardInside=True, emojiChoices=1383)
    s.expect("emoji-octopus", emojiCategory=0, emojiChoices=1)
    s.expect("emoji-choice", modal=False, emojiChoice=True, draftChars=1)

    s.run("chat-suggestions", room=True)
    s.expect("menu-people", suggestions=3, suggestionPage=3, selectedSuggestion=1)
    s.expect("menu-mention", draftChars=6, suggesting=False, messages=2)
    s.expect("menu-all", suggestions=24, selectedSuggestion=1, suggestionPage=6, suggestionScrolled=False)
    s.expect("menu-down", suggestions=24, selectedSuggestion=7, suggestionScrolled=True)
    s.expect("menu-last", selectedSuggestion=24, suggestionScrolled=True)
    s.expect("menu-reminders", modal=True, reminderList=True, draftChars=0)
    s.expect("menu-details", modal=False, details=1, draftChars=0)
    s.expect("menu-private", direct=True, suggestions=2)
    s.expect("menu-emoji", suggestions=1383, suggestionScrolled=False, suggestionPage=6)
    offset = s.rows["menu-emoji"]["chatOffset"]
    s.expect("menu-page", selectedSuggestion=13, suggestionScrolled=True, chatOffset=offset)
    s.expect("menu-wheel", suggesting=True, chatOffset=offset)
    if s.rows["menu-wheel"]["selectedSuggestion"] >= 13:
        raise AssertionError("Scrolling the suggestion menu did not move the selection")
    s.expect("menu-pick", direct=True, suggesting=False, chatOffset=offset, privateMessages=1000)
    s.run("chat-keys", room=True)
    s.expect("key-emoji", modal=False, chatCard=True, cardInside=True, draftChars=7)
    s.expect("key-multiple", modal=False, chatCard=True, cardInside=True, draftChars=1)
    s.expect("key-insert", modal=False, draftChars=2, emojiText=True)
    s.expect("key-navigate", modal=False, chatCard=True, cardInside=True, messages=3)
    s.expect("key-second", modal=False, draftChars=1)
    s.expect("key-shrug", messages=4, shortcutShrug=True)
    s.expect("key-quote", messages=5, shortcutQuote=True)
    s.expect("key-help", modal=True)
    s.expect("key-gifs", modal=True, stickers=0)
    s.expect("key-mentions", modal=False, chatFilter="mentions")

    s.run("chat-stickers", room=True)
    s.expect("stickers-sheet", modal=True, stickers=0, stickersReady=True)
    s.expect("sticker-staged", modal=False, draftChars=10, messages=2)
    s.expect("sticker-sent", stickerPosts=1, messages=3, draftChars=0)
    s.expect("sticker-import", stickerPreview=True, stickers=0)
    s.expect("sticker-starred", stickerPreview=False, stickers=1, starredStickers=1)
    s.expect("sticker-find", stickers=1, starredStickers=1)
    s.expect("sticker-attached", draftFiles=1, messages=3)
    s.expect("sticker-custom", messages=4, pictures=1, draftFiles=0)
    s.expect("sticker-removing", stickers=1)
    s.expect("sticker-cleared", stickers=0, messages=4, pictures=1)
    s.expect("sticker-results", searching=True, chatResults=2)

    s.run("chat-audio", room=True)
    s.expect("audio-received", files=1, audioReady=False, audioPlaying=False)
    s.expect("audio-playing", audioReady=True, audioPlaying=True)
    s.expect("audio-paused", audioReady=True, audioPlaying=False)
    if not 67 <= s.rows["audio-paused"]["audioAt"] <= 73:
        raise AssertionError("Audio seek must move the paused cursor")
    s.expect("audio-resumed", audioReady=True, audioPlaying=True)
    s.expect("audio-stopped", direct=True, audioReady=False, audioPlaying=False)

    s.run("chat-video", room=True)
    s.expect("movie-ready", files=1, modal=False)
    s.expect("movie-playback", movieFrames=120, moviePlaying=True, movieMuted=True, movieAudio=True)
    s.expect("movie-paused", moviePlaying=False, movieMuted=True, movieExpanded=False)
    s.expect("movie-expanded", moviePlaying=True, movieMuted=False, movieExpanded=True)
    s.expect("movie-rewound", moviePlaying=True, movieMuted=False, movieExpanded=True)
    s.expect("movie-finished", modal=False)
    s.expect("movie-cancel", modal=False)
    if not 58 <= s.rows["movie-paused"]["moviePosition"] <= 62:
        raise AssertionError("Seeking did not select the middle frame")
    if s.rows["movie-rewound"]["moviePosition"] >= s.rows["movie-expanded"]["moviePosition"]:
        raise AssertionError("Home did not rewind the preview")
    s.checks += 2

    _chat_note(s)

    s.run("chat-markup", room=True)
    s.expect("format-bold", draftChars=9, formatTools=False)
    s.expect("format-plain", draftChars=5)
    s.expect("format-preview", draftChars=9, draftPreview=True, draftUnderline=True, formatTools=True)
    s.expect("format-code", messages=4, draftChars=0, formatTools=False)
    s.expect("format-emoji", messages=5, lastWords=3)
    s.expect("format-small", messages=5, lastWords=3)

    s.run("chat-long", room=True)
    s.expect("long-end", privateMessages=1000, chatAway=False)
    s.expect("long-search", searching=True, chatResults=1)
    s.expect("long-jump", searching=False, chatAway=True, chatJump=True)
    s.expect("long-small", chatAway=True, privateMessages=1000)
    s.expect("long-back", chatAway=False, privateMessages=1000)
    s.expect("long-page-up", chatAway=True)
    s.expect("long-page-down", chatAway=False)
    s.expect("long-home", chatOffset=0, chatAway=True, chatLimit=1000)
    s.expect("long-key-end", chatAway=False, privateMessages=1000)
    for tag in ("long-end", "long-jump", "long-small", "long-back", "long-home", "long-key-end"):
        if s.rows[tag]["chatSkipped"] < 900:
            raise AssertionError(f"Expected clipped chat rows to reuse measurements on {tag}")
        s.checks += 1

    s.run("chat-broadcast", room=True)
    s.expect("broadcast-pick", modal=False, draftChars=5, messages=2)
    s.expect("broadcast-verify", modal=True, draftChars=30, messages=2)
    s.expect("broadcast-cancel", modal=False, draftChars=30, channelMentions=0)
    s.expect("broadcast-sent", modal=False, channelMentions=1, draftChars=0, messages=3)
    s.expect("broadcast-quiet", modal=False, channelMentions=2, silentRows=1, messages=4)
    s.expect("broadcast-dm", modal=False, direct=True, privateMessages=2, channelMentions=2)

    s.run("chat-silent", room=True)
    s.expect("silent-channel", channelSound=True, channelPlayed=False)
    s.expect("silent-compose", silentDraft=True, draftChars=20)
    s.expect("silent-post", messages=3, silentRows=1, draftChars=0)
    s.expect("silent-edit", messages=3, silentRows=1, chatEdited=1)
    s.expect("silent-files", messages=5, silentRows=3, pictures=2, draftFiles=0)
    s.expect("silent-dm", direct=True, roomUnread=1, channelPlayed=False, desktopAlerts=True,
             desktopDot=True, desktopCandidates=0)
    s.expect("alert-dm", direct=True, roomUnread=2, channelPlayed=True, desktopCandidates=1)
    s.expect("silent-dm-reply", direct=True, chatReplies=1, silentRows=1)

    s.run("chat-polls", room=True)
    s.expect("poll-ten", modal=True, chatPolls=0)
    s.expect("poll-multiple", pollChoices=10, pollOpen=True, pollMulti=True, pollHours=4, chatVotes=2)
    s.expect("poll-people", modal=True, chatVotes=2)
    s.expect("poll-removed", modal=False, chatVotes=0)
    s.expect("poll-confirm", modal=True, chatVotes=1, pollOpen=True)
    s.expect("poll-closed", modal=False, chatVotes=1, pollChoices=10, pollOpen=False, chatEdited=1)
    s.expect("poll-results", modal=True, chatVotes=1, pollOpen=False)

    with TemporaryDirectory(prefix="manga-hidden-") as tmp:
        h = Session(s.args, Path(tmp))
        h.run("chat-hide", room=True)
        h.expect("hide-options", modal=True, hiddenChats=0, privateMessages=1)
        h.expect("hide-empty", modal=False, direct=False, hiddenChats=1, localMessages=2)
        h.expect("hide-list", direct=False, hiddenChats=1, localMessages=2)
        h.expect("hide-open", direct=True, hiddenChats=0, privateMessages=1)
        h.expect("hide-return", direct=False, hiddenChats=0, localMessages=4)
        h.expect("hide-rest", direct=False, hiddenChats=1, localMessages=4)
        h.run("reopen-hidden")
        h.expect("hide-restart", hiddenChats=1, favoriteChat=False, localMessages=4, privateMessages=2)
        h.expect("hide-offline", hiddenChats=0, favoriteChat=True, chatConnected=False, privateMessages=2)
        s.checks += h.checks

    # Only explicitly enabled text drafts persist. Reopen with no peers to
    # ensure a pending attachment or interrupted edit is never sent/restored.
    with TemporaryDirectory(prefix="manga-drafts-") as tmp:
        d = Session(s.args, Path(tmp))
        d.run("chat-drafts", room=True)
        d.expect("draft-choice", rememberDrafts=False, textDrafts=2, modal=True)
        d.expect("draft-remember", rememberDrafts=True, expectedDraft=True)
        d.expect("draft-private", direct=True, rememberDrafts=True, replying=True,
                 textDrafts=1, draftFiles=1, expectedDraft=True)
        d.expect("draft-interrupted", direct=False, editing=True, textDrafts=2, messages=3)
        d.run("reopen-drafts")
        d.expect("draft-base", rememberDrafts=True, textDrafts=2, expectedDraft=True,
                 editing=False, messages=3)
        d.expect("draft-topic", chatFilter="topic", expectedDraft=True)
        d.expect("draft-confirm", modal=True, textDrafts=2, expectedDraft=True)
        d.expect("draft-removed", textDrafts=1, expectedDraft=True)
        d.expect("draft-disabled", textDrafts=1, rememberDrafts=False)
        d.expect("draft-offline-main", direct=True, chatConnected=False, replying=False, textDrafts=1,
                 draftChars=0, chatFilter="all")
        d.expect("draft-offline", direct=True, chatConnected=False, replying=True, chatFilter="topic",
                 expectedDraft=True, draftFiles=0, rememberDrafts=True)
        d.expect("draft-deleted", textDrafts=0, draftChars=0, replying=False)
        d.run("erased-drafts")
        d.expect("draft-room-empty", textDrafts=0, rememberDrafts=False, draftChars=0)
        d.expect("draft-private-empty", textDrafts=0, rememberDrafts=True, direct=True,
                 draftChars=0, replying=False)
        for tag in ("draft-sent", "draft-undo"):
            d.expect(tag, draftChars=0, draftPending=False, messages=4, rememberDrafts=True)
        d.expect("draft-caption", textDrafts=1, draftFiles=1, draftPending=False)
        d.expect("draft-file-sent", draftChars=0, draftFiles=0, draftPending=False, messages=5)
        d.run("sent-drafts")
        d.expect("draft-unrestored", draftChars=0, draftFiles=0, textDrafts=0, messages=5,
                 rememberDrafts=True)
        s.checks += d.checks

    with TemporaryDirectory(prefix="manga-reminders-") as tmp:
        t = Session(s.args, Path(tmp))
        t.run("chat-reminders", room=True)
        t.expect("later-set", messageReminders=1, dueReminders=0, savedMessages=1)
        t.expect("later-edit", modal=True, messageReminders=1)
        t.expect("later-due", dueReminders=1, roomUnread=0, pendingChat=0)
        t.expect("later-list", reminderList=True, includePrivate=False, found=1, dueReminders=1)
        t.expect("later-snoozed", reminderList=True, found=1, messageReminders=1, dueReminders=0)
        t.expect("later-public", direct=False, reminderList=True, found=1, includePrivate=False, dueReminders=1)
        t.expect("later-all", reminderList=True, found=2, includePrivate=True, dueReminders=1)
        t.expect("later-private", direct=True, messageReminders=1, dueReminders=1, privateUnread=0)
        t.run("reopen-reminders")
        t.expect("later-restart", reminderList=True, found=2, includePrivate=True, dueReminders=1)
        t.expect("later-cleared", found=1, dueReminders=0, messageReminders=1)
        t.expect("later-empty", found=0, dueReminders=0, messageReminders=0)
        t.expect("later-kept", modal=False, savedMessages=1, messageReminders=0)
        t.expect("later-unavailable", reminderList=True, found=1, dueReminders=1)
        t.expect("later-dismissed", reminderList=True, found=0, dueReminders=0)
        s.checks += t.checks

    # Exercise the same guest responders and the explicit offline restart in the preview.
    with TemporaryDirectory(prefix="manga-preview-") as tmp:
        p = Session(s.args, Path(tmp))
        p.run("chat-welcome", room=True, save=True)
        p.expect("welcome-reply", messages=7, silentRows=1, chatReplies=1, chatVotes=3)
        p.expect("welcome-topic", messages=9, chatFilter="topic", topicPosts=2, chatReplies=3, chatVotes=4)
        p.expect("welcome-votes", messages=10, pollChoices=2, chatPolls=2, chatVotes=6)
        p.expect("welcome-direct", direct=True, privateGroup=False, chatReplies=1, privateMessages=3)
        p.expect("welcome-group", privateGroup=True, chatReplies=2, privateMessages=3, localMessages=7)
        p.expect("welcome-panel", modal=True, chatConnected=True)
        (p.profile / "qa-review-request").unlink()
        p.run("chat-review-test", save=True)
        p.expect("welcome-restored", privateGroup=True, voices=0, chatConnected=True, localMessages=7,
                 privateMessages=3, chatReplies=2)
        p.expect("welcome-offline", modal=True, chatConnected=True)
        p.expect("welcome-shortcuts", modal=True)
        s.checks += p.checks

    _chat_delivery(s)


def main():
    suites = {fn.__name__: fn for fn in (controls, navigation, trust, appearance, server_photo, sidebar, trim, hub, hub_switch, packages, private_files, chat)}
    if sys.platform == "darwin":
        suites["dock"] = dock
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--executable", type=Path, default=ROOT / "target" / "debug" / CLIENT)
    args.add_argument("--lang", choices=LANGUAGES, default="en")
    args.add_argument("--suite", choices=[*suites, "delivery"])
    options = args.parse_args()
    options.executable = options.executable.resolve(strict=True)
    if options.executable.name.lower() != CLIENT or options.executable.parent.name != "debug":
        args.error("Use the debug executable in the Cargo target directory")
    # A full run already includes the delivery checks as part of chat.
    if options.suite == "delivery":
        suites = {"delivery": delivery}
    for name, run in suites.items():
        if options.suite and options.suite != name:
            continue
        with TemporaryDirectory(prefix="manga-desktop-") as out:
            session = Session(options, Path(out))
            run(session)
            print(f"{name} passed {session.checks} checks ({options.lang})", flush=True)


if __name__ == "__main__":
    main()

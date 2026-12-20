#!/usr/bin/env python3
"""Run Manga's debug UI on a desktop with temporary profiles and loopback peers.

Build with cargo build --locked --bin moxim first. The scenarios use synthetic
input, microphones, users and messages. Use a desktop session with working
graphics and audio, e.g. a nested compositor and a test PipeWire server.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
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
        print(f"Playing {scenario} ...", flush=True)
        timeout = 90
        if scenario == "dock":
            timeout += 2 * min(3600, max(2, int(self.env.get("MOXIM_QA_MINIMIZED", "2"))))
        subprocess.run(cmd, cwd=self.args.executable.parent, env=self.env,
                       input=json.dumps(LOOPBACK).encode() if room else b"",
                       timeout=timeout, check=True)
        if (self.profile / "qa-timeout").exists():
            raise AssertionError(f"{scenario} timed out waiting for a client")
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
    s.expect("actions-emoji", editing=True, modal=True)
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


def main():
    suites = {fn.__name__: fn for fn in (controls, navigation, trust, appearance, server_photo, sidebar)}
    if sys.platform == "darwin":
        suites["dock"] = dock
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--executable", type=Path, default=ROOT / "target" / "debug" / CLIENT)
    args.add_argument("--lang", choices=LANGUAGES, default="en")
    args.add_argument("--suite", choices=suites)
    options = args.parse_args()
    options.executable = options.executable.resolve(strict=True)
    if options.executable.name.lower() != CLIENT or options.executable.parent.name != "debug":
        args.error("Use the debug executable in the Cargo target directory")
    for name, run in suites.items():
        if options.suite and options.suite != name:
            continue
        with TemporaryDirectory(prefix="manga-desktop-") as out:
            session = Session(options, Path(out))
            run(session)
            print(f"{name} passed {session.checks} checks ({options.lang})", flush=True)


if __name__ == "__main__":
    main()

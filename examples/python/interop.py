"""A narrow reference client for the two-channel Rust echo fixture.

The invitation and ephemeral Ed25519 key never leave this process and its
loopback connection. This example deliberately handles just one owner and
one scoped text channel. It has no durable state or background listener.
"""

import argparse
import socket
import subprocess
import sys
from contextlib import contextmanager
from hashlib import sha256
from pathlib import Path
from secrets import randbits
from time import time_ns

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from wire import Link, check, decode, encode, parse, sign, verify

PROFILE = {"name": "Python", "avatar": 2}


def now():
    return time_ns() // 1_000_000


def loopback(route):
    check(route.keys() == {"lan"})
    host, port = route["lan"].split(":")
    check(host == "127.0.0.1" and 1024 <= int(port) <= 65535)
    return host, int(port)


def invitation(code):
    check(code.startswith("P2P1-") and len(code) <= 2048)
    doc = parse(decode(code[5:]))
    server = parse(decode(doc["data"]))["server"]
    offer = verify(server, "invite", doc, 920)
    check(offer["policy"] == "isolated" and offer["single"] is True)
    check(offer["scope"] > 0 and offer["expires"] > now())
    check(len(decode(offer["token"])) == 32)
    return offer, loopback(offer["route"])


def check_card(server, card, route):
    permit = verify(server, "permit", card["proof"], 512)
    check(permit == {"server": server, "device": server, "scope": 0})
    record = verify(server, "route", card["route"], 512)
    check(record["server"] == record["device"] == server)
    check(record["counter"] > 0 and record["route"] == route)


def catalog(index, server, device, scope, kind):
    charter = verify(server, "charter", index["seal"], 32768)
    check(charter["server"] == server and charter["policy"] == "isolated")
    # These fixed fixtures never issue a ban. Reject a different directory.
    check(charter["revision"] > 0 and charter["banned"] == [])
    check(device != server)
    # The signed index commits to two descriptions. Only one is disclosed.
    check(len(charter["channels"]) == 2 and len(index["entries"]) == 1)
    raw = index["entries"][0].encode()
    check(len(raw) <= 512)
    record = {"id": scope, "hash": encode(sha256(raw).digest())}
    check(record in charter["channels"])
    room = parse(raw)
    check(room["id"] == scope and room["name"] == "Shared")
    check(room["kind"] == kind and room["generation"] > 0)
    return room


def event(key, proof, server, room, text):
    body = {
        "server": server,
        "room": room["id"],
        "generation": room["generation"],
        "author": key.public_key().public_bytes_raw().hex(),
        "nonce": randbits(64) or 1,
        "created": now(),
        "revision": 1,
        "change": {"post": {"profile": PROFILE, "text": text}},
    }
    return {"proof": proof, "body": sign(key, "history", body)}


def await_reply(link, server, room, replay):
    for _ in range(64):
        msg = link.receive()
        if msg["t"] == "ping":
            link.send("pong", nonce=msg["nonce"], clock=now())
        if msg["t"] != "history":
            continue
        check(msg["room"] == room["id"] and len(msg["events"]) <= 3)
        check(msg["fresh"] == (not replay))
        for item in msg["events"]:
            signer = verify(server, "permit", item["proof"], 512)
            if signer["device"] != server:
                continue  # Ignore the echo of our own post.
            check(signer["server"] == server and signer["scope"] == 0)
            note = verify(server, "history", item["body"], 7168)
            check(note["author"] == note["server"] == server)
            check(note["room"] == room["id"] and note["generation"] == room["generation"])
            check(0 < note["created"] <= now() + 600_000)
            check(note["nonce"] > 0 and note["revision"] == 1)
            check(note["change"]["post"]["text"] == "Olá, Python 👋")
            return item
    raise TimeoutError("expected a signed history event")


def enroll(link, offer, device, kind):
    server, scope = offer["server"], offer["scope"]
    link.send("enroll", token=offer.pop("token"))
    grant = link.receive()
    check(grant["t"] == "grant")
    check_card(server, grant["owner"], offer["route"])
    proof = grant["proof"]
    expected = {"server": server, "device": device, "scope": scope}
    check(verify(server, "permit", proof, 512) == expected)
    room = catalog(grant["catalog"], server, device, scope, kind)
    return proof, room


def send_hello(link, server, key, proof, port, counter):
    device = key.public_key().public_bytes_raw().hex()
    advert = {
        "device": device,
        "server": server,
        "counter": counter,
        "route": {"lan": f"127.0.0.1:{port}"},
    }
    link.send("hello", card={"proof": proof, "route": sign(key, "route", advert)})
    welcome = link.receive()
    check(welcome["t"] == "welcome")
    return welcome["card"]


def identify(link, offer, key, proof, port, counter=1):
    server = offer["server"]
    remote = send_hello(link, server, key, proof, port, counter)
    check_card(server, remote, offer["route"])


def exercise(code, port):
    offer, addr = invitation(code)
    server, scope = offer["server"], offer["scope"]
    key = Ed25519PrivateKey.generate()
    device = key.public_key().public_bytes_raw().hex()
    for counter in (1, 2):
        with socket.create_connection(addr, timeout=5) as stream:
            link = Link(stream, server, key)
            if counter == 1:
                proof, room = enroll(link, offer, device, "text")
            identify(link, offer, key, proof, port, counter)
            link.send(
                "presence",
                state=dict(profile=PROFILE, room=0, mic=False, deaf=False, watching=False,
                           help="never", mbps=0, live=None),
            )
            if counter == 1:
                greeting = event(key, proof, server, room, "Olá, Rust 👋")
                link.send("history", room=scope, events=[greeting], fresh=True)
                original = await_reply(link, server, room, replay=False)
            else:
                link.send("have", room=scope, generation=room["generation"], fingerprints=[])
                replayed = await_reply(link, server, room, replay=True)
                check(replayed == original)
                ack = event(key, proof, server, room, "ack")
                link.send("history", room=scope, events=[ack], fresh=True)
                stream.shutdown(socket.SHUT_WR)


@contextmanager
def fixture(path):
    with subprocess.Popen([path], stdout=subprocess.PIPE) as child:
        try:
            yield child.stdout.readline(2049).decode("ascii").strip()
            check(child.wait(timeout=8) == 0)
        finally:
            if child.poll() is None:
                child.kill()


def run(name, exercise, description):
    exe = name + ".exe" if sys.platform == "win32" else name
    default = Path(__file__).resolve().parents[2] / "target/debug/examples" / exe
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("--server", type=Path, default=default)
    args = parser.parse_args()
    with fixture(args.server) as token, socket.socket() as reserved:
        reserved.bind(("127.0.0.1", 0))
        exercise(token, reserved.getsockname()[1])


if __name__ == "__main__":
    run("echo", exercise, __doc__)
    print("OK: Noise identity, scoped enrollment, signed messages, reconnect and history")

"""Discover a non-owner, keep the link, then redial after the owner exits.

Fixture only. Both guests hold permits for the same single text channel in
an immutable directory with no bans. Only loopback destinations are allowed.
"""

import socket
from hashlib import sha256

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

from interop import PROFILE, enroll, event, identify, invitation, loopback, now, run, send_hello
from wire import Link, check, verify


def short_id(key):
    return max(2, int.from_bytes(sha256(bytes.fromhex(key)).digest()[:4], "big"))


def contact(server, device, scope, card):
    # Trust the owner for the permission, the device for the route.
    permit = verify(server, "permit", card["proof"], 512)
    peer = permit["device"]
    check(permit == {"server": server, "device": peer, "scope": scope})
    check(peer not in (server, device) and short_id(peer) != short_id(device))
    record = verify(peer, "route", card["route"], 512)
    check(record["server"] == server and record["device"] == peer)
    check(type(record["counter"]) is int and 1 <= record["counter"] < 2**64)
    return peer, loopback(record["route"])


def presence(link):
    link.send("presence", state=dict(profile=PROFILE, room=0, mic=False, deaf=False,
                                     watching=False, help="never", mbps=0, live=None))


def controls(link, kind):
    for _ in range(64):
        msg = link.receive()
        if msg["t"] == "ping":
            link.send("pong", nonce=msg["nonce"], clock=now())
        elif msg["t"] == kind:
            yield msg
    raise TimeoutError(f"expected {kind}")


def discover(owner, server, device, scope):
    owner.send("find", target=device)
    for msg in controls(owner, "peers"):
        check(len(msg["cards"]) <= 11)
        for card in msg["cards"]:
            peer, addr = contact(server, device, scope, card)
            return card, peer, addr


def reply(link, card, peer, server, room, expected, fresh=True):
    for msg in controls(link, "history"):
        check(msg["room"] == room["id"] and len(msg["events"]) <= 3)
        for item in msg["events"]:
            if item["proof"] != card["proof"]:
                continue  # Only accept messages from the verified second guest.
            body = verify(peer, "history", item["body"], 7168)
            check(body["server"] == server and body["author"] == peer)
            check(body["room"] == room["id"] and body["generation"] == room["generation"])
            check(0 < body["created"] <= now() + 600_000)
            check(body["nonce"] > 0 and body["revision"] == 1)
            if body["change"]["post"]["text"] == expected:
                check(msg["fresh"] is fresh)
                return item


def owner_closed(link):
    # The fixture must actually close the owner link before the second exchange.
    for _ in range(64):
        try:
            link.receive()
        except (EOFError, ConnectionResetError):
            return
    raise ValueError("owner remained connected")


def exercise(code, port):
    offer, addr = invitation(code)
    server, scope = offer["server"], offer["scope"]
    key = Ed25519PrivateKey.generate()
    device = key.public_key().public_bytes_raw().hex()

    def say(link, text):
        post = event(key, proof, server, room, text)
        link.send("history", room=scope, events=[post], fresh=True)

    def connect(stream, counter):
        # Reauthenticate the discovered key and require the very same signed
        # card. A production client must also handle newer route counters.
        link = Link(stream, peer, key, server)
        check(send_hello(link, server, key, proof, port, counter) == card)
        presence(link)
        return link

    with socket.create_connection(addr, timeout=8) as original:
        owner = Link(original, server, key, server)
        proof, room = enroll(owner, offer, device, "text")
        identify(owner, offer, key, proof, port)
        presence(owner)
        card, peer, address = discover(owner, server, device, scope)

        with socket.create_connection(address, timeout=8) as stream:
            guest = connect(stream, 1)
            say(guest, "together")
            reply(guest, card, peer, server, room, "owner offline")
            owner_closed(owner)
            say(guest, "after exit")
            confirmation = reply(guest, card, peer, server, room, "confirmed")
            guest.finish()

    # No owner, no open links and no bearer token. Reuse the verified card.
    with socket.create_connection(address, timeout=8) as stream:
        guest = connect(stream, 2)
        guest.send("have", room=scope, generation=room["generation"], fingerprints=[])
        recovered = reply(guest, card, peer, server, room, "confirmed", fresh=False)
        check(recovered == confirmation)
        say(guest, "replayed")
        guest.finish()


if __name__ == "__main__":
    run("handover", exercise, __doc__)
    print("OK: signed discovery, non-owner link, owner loss, reconnect and replay")

"""Reproduce the public, deliberately deterministic draft 1 conformance data.

These fixed test seeds, timestamps, nonces and keys are never valid for real use.
Run with --write to refresh the fixture after a deliberate wire version change.
"""

import argparse
import json
import struct
import warnings
from hashlib import sha256
from pathlib import Path

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
from noise.connection import Keypair, NoiseConnection
from wire import check, decode, encode, message, pack, sign

TARGET = Path(__file__).resolve().parents[2] / "mesh/tests/vectors.json"
# One synthetic black 1280x720 H.264 IDR, FLV configuration and 10 ms mono tone.
INIT = "RkxWAQEAAAAJAAAAAAkAADIAAAAAAAAAFwAAAAABZAAf_-EAGGdkAB-ssgCgC3YCIAAAAwAgAAAHkeMGSQEABmjrw8siwP34-AAAAAA9"
PICTURE = (
    "CQABDgAAAAAAAAAXAQAAAAAAAIFliIQEr_73rd-BTcMrNWu6Vzi0y6uUND1R9pSmeLZIAAADAAADAAADAAAD"
    "AMYmtDm1EcOH-g8AAAMAAAMB8gABjAACKgAELAANQAAyQADiAAP4ABMgAIaAA-wAGKAA6wAAAwAAAwAAAwAA"
    "AwAAAwAAAwAAAwAAAwAAAwAAAwAAW8EAAACAZQA5iIhASv_-963fgU3DKzVrulc4tMurlDQ9UfaUpni2SAAA"
    "AwAAAwAAAwAAAwDGJrQ5tRHDh_oPAAADAAADAfIAAYwAAioABCwADUAAMkAA4gAD-AATIACGgAPsABigAOsA"
    "AAMAAAMAAAMAAAMAAAMAAAMAAAMAAAMAAAMACAkAAAEZ"
)
# A 128 by 128 RGBA8 swatch. Pin bytes to avoid encoder-dependent digests.
PHOTO = (
    "iVBORw0KGgoAAAANSUhEUgAAAIAAAACACAYAAADDPmHLAAAA8klEQVR42u3SMQ0AAAjAMAzhBJn4BBsk9JiBpVHZ"
    "o7-FCQAYAYAAEAACQAAIAAEgAASAABAAAkAACAABIAAEgAAQAAJAAAgAASAABIAAEAACQAAIAAEgAASAABAAAkAA"
    "CAABIAAEgAAQAAJAAAgAASAABIAAEAACQAAIAAEgAASAABAAAkAACAABIAAEgAAQAAJAAAgAASAABIAAEAACQAAI"
    "AAEgAASAABAAAgAAEwAwAgABIAAEgAAQAAJAAAgAASAABIAAEAACQAAIAAEgAASAABAAAkAACAABIAAEgAAQAAJA"
    "AAgAASAABIAAEAACQDdasWsH6pOnG6MAAAAASUVORK5CYII"
)
OPUS = "8LTNZszLqOSkS3cqcJweBjdIeka5TZcyxn0nzWIS8uz7ucyesyOzlLnBwzHNMteMlkZJQNCLjOaBOZtt"


def repeated(value):
    return bytes([value]) * 32


def digest(data):
    return sha256(data).digest()


def prefix(raw):
    return int.from_bytes(digest(raw)[:8], "big")


def noise_fixture(owner, guest, enroll):
    def channel(client, value):
        conn = NoiseConnection.from_name(b"Noise_NN_25519_ChaChaPoly_BLAKE2s")
        if client:
            conn.set_as_initiator()
        else:
            conn.set_as_responder()
        conn.set_prologue(b"p2p-room/1")
        conn.set_keypair_from_private_bytes(Keypair.EPHEMERAL, repeated(value))
        with warnings.catch_warnings():
            # The library warns about test-only ephemeral keys.
            warnings.simplefilter("ignore", UserWarning)
            conn.start_handshake()
        return conn

    def record(raw):
        return encode(len(raw).to_bytes(2, "big") + raw)

    a, b = channel(True, 5), channel(False, 6)
    hello = a.write_message()
    b.read_message(hello)
    answer = b.write_message()
    a.read_message(answer)
    h = a.get_handshake_hash()
    check(h == b.get_handshake_hash())

    def auth(key, role):
        return key.public_key().public_bytes_raw() + key.sign(message("lan-" + role, h))

    first = b.encrypt(auth(owner, "responder"))
    second = a.encrypt(auth(guest, "initiator"))
    payload = b"\x00" + pack(enroll)
    frame = a.encrypt(len(payload).to_bytes(4, "big") + payload)
    return dict(
        initiator_hello=record(hello), responder_hello=record(answer),
        handshake_hash=encode(h), responder_auth=record(first),
        initiator_auth=record(second), enroll=record(frame),
    )


def vectors():
    owner, guest = (Ed25519PrivateKey.from_private_bytes(repeated(i)) for i in (1, 2))
    server, device = (key.public_key().public_bytes_raw().hex() for key in (owner, guest))
    user = max(2, int.from_bytes(digest(bytes.fromhex(device))[:4], "big"))
    room, generation = 81, 0xF001020304050607
    clock, seq, nonce = 1_700_000_000_000, 1, 0xEEAABBCCDDEEFF00
    stream, epoch = 0xCC21222324252627, 0xDD10111213141516
    server_addr, guest_addr = {"lan": "127.0.0.1:45000"}, {"lan": "127.0.0.1:45001"}
    secret = repeated(4)
    offer = dict(server=server, name="Arcade", policy="isolated", route=server_addr,
                 token=encode(repeated(3)), expires=0, single=True, scope=room)
    invite = "P2P1-" + encode(pack(sign(owner, "invite", offer)))

    def card(key, address, scope):
        subject = dict(server=server, device=key.public_key().public_bytes_raw().hex())
        return dict(
            proof=sign(owner, "permit", dict(**subject, scope=scope)),
            route=sign(key, "route", dict(**subject, counter=1, route=address)),
        )

    host_card = card(owner, server_addr, 0)
    guest_card = card(guest, guest_addr, room)
    entry = pack(dict(id=room, name="Jogo", icon=1, kind="voice", generation=generation))
    charter = dict(server=server, revision=1, name="Arcade", icon=0, policy="isolated",
                   channels=[dict(id=room, hash=encode(digest(entry)))], banned=[])
    catalog = dict(seal=sign(owner, "charter", charter), entries=[entry.decode()])
    profile = dict(name="João", avatar=3)
    video = dict(user=user, quality=dict(height=720, fps=30), audio=False,
                 demo=True, since=clock, stream=stream)
    presence = dict(profile=profile, room=room, mic=True, deaf=False, watching=False,
                    help="never", mbps=0, live=video)
    post = dict(post=dict(profile=profile, text="Olá 🌙"))
    note = dict(server=server, room=room, generation=generation, author=device,
                nonce=nonce, created=clock, revision=1, change=post)
    event = dict(proof=guest_card["proof"], body=sign(guest, "history", note))
    mid = max(1, prefix(bytes.fromhex(device) + struct.pack(">QQQ", generation, nonce, clock)))
    fingerprint = prefix(event["body"]["sig"].encode())
    plan = dict(room=room, stream=stream, epoch=epoch, first_seq=seq,
                via=device, forward=[], secret=encode(secret))
    enroll = dict(t="enroll", token=offer["token"])
    def photo_update(version, photo):
        body = dict(server=server, device=device, version=version, photo=photo)
        return dict(t="photo_update", update=sign(guest, "profile-photo", body))

    def sound_update(key, revision, **change):
        author = key.public_key().public_bytes_raw().hex()
        body = dict(server=server, author=author, revision=revision, change=change)
        return dict(t="sound_update", update=sign(key, "soundboard", body))

    # One padded 20 ms stereo Opus silence packet with 480 audible frames.
    clip = struct.pack("<I", 480) + bytes([0xff, 0x41, 235, 0xff, 0xfe]) + bytes(235)
    labels = dict(name="Rufar", category="Trilha", icon=dict(emoji=3))
    sound = dict(labels=labels, frames=480, hash=encode(digest(clip)))
    controls = [
        enroll, dict(t="grant", owner=host_card, proof=guest_card["proof"], catalog=catalog),
        dict(t="refuse"), dict(t="hello", card=guest_card), dict(t="welcome", card=host_card),
        dict(t="directory", catalog=catalog), dict(t="presence", state=presence),
        dict(t="find", target=device), dict(t="peers", cards=[guest_card]),
        dict(t="have", room=room, generation=generation, fingerprints=[fingerprint]),
        dict(t="history", room=room, events=[event], fresh=True),
        dict(t="typing", room=room), dict(t="direct", note=dict(say=dict(id=7, text="OK"))),
        dict(t="ping", nonce=nonce), dict(t="pong", nonce=nonce, clock=clock),
        dict(t="plan", assignment=plan), dict(t="fallback", stream=stream, epoch=epoch),
        dict(t="cut", stream=stream),
        dict(t="away", away=True),
        dict(t="roster", members=[dict(device=device, scope=0, profile=profile, status="offline")]),
        dict(t="ping", nonce=int.from_bytes(b"dTpic001", "big")),
        photo_update(clock, dict(png=encode(digest(decode(PHOTO))))),
        dict(t="photo_get", version=clock),
        dict(t="photo_data", version=clock, png=PHOTO),
        photo_update(clock + 1, "removed"),
        dict(t="ping", nonce=int.from_bytes(b"dTpic002", "big")),
        dict(t="photo_cached", author=device, available=True,
             update=photo_update(clock, dict(png=encode(digest(decode(PHOTO)))))["update"]),
        dict(t="photo_cache_get", author=device, version=clock),
        dict(t="photo_cache_data", author=device, version=clock, png=PHOTO),
        dict(t="photo_cached", author=device, available=False,
             update=photo_update(clock + 1, "removed")["update"]),
        dict(t="ping", nonce=int.from_bytes(b"dTsnd001", "big")),
        sound_update(owner, clock, kind="rules", permissions=dict(edit=False, broadcast=True)),
        sound_update(guest, clock, kind="category", name="Trilha"),
        sound_update(guest, clock + 1, kind="slot", slot=0, sound=sound),
        dict(t="sound_get", slot=0, revision=clock + 1, request=44),
        dict(t="sound_chunk", request=44, offset=0, data=encode(clip)),
        dict(t="sound_edit", slot=0, revision=clock + 1, labels=dict(labels, name="Tambor")),
        dict(t="ping", nonce=int.from_bytes(b"dTsnd002", "big")),
        dict(t="sound_cached", author=device, available=True,
             update=sound_update(guest, clock + 1, kind="slot", slot=0, sound=sound)["update"]),
        dict(t="sound_cache_get", author=device, slot=0, revision=clock + 1, request=45),
        dict(t="sound_chunk", request=45, offset=0, data=encode(clip)),
        dict(t="sound_play", room=room, author=device, slot=0, revision=clock + 1),
        sound_update(guest, clock + 2, kind="slot", slot=0, sound=None),
        dict(t="sound_cached", author=device, available=False,
             update=sound_update(guest, clock + 2, kind="slot", slot=0, sound=None)["update"]),
        dict(t="ping", nonce=int.from_bytes(b"dTsnd003", "big")),
        dict(t="sound_shared", proof=guest_card["proof"], available=True,
             update=sound_update(guest, clock + 1, kind="slot", slot=0, sound=sound)["update"]),
        dict(t="sound_miss", request=46),
        dict(t="sound_cancel", request=48),
        dict(t="sound_pause", room=room, author=device, slot=0, revision=clock + 1, paused=True),
        dict(t="sound_pause", room=room, author=device, slot=0, revision=clock + 1, paused=False),
        dict(t="sound_shared", proof=guest_card["proof"], available=False,
             update=sound_update(guest, clock + 2, kind="slot", slot=0, sound=None)["update"]),
    ]
    # A 4 x 3 violet baseline JPEG with no private metadata.
    jpg = (
        "_9j_4AAQSkZJRgABAQAAAQABAAD_2wBDAAUDBAQEAwUEBAQFBQUGBwwIBwcHBw8LCwkMEQ8SEhEPERETFhwX"
        "ExQaFRERGCEYGh0dHx8fExciJCIeJBweHx7_2wBDAQUFBQcGBw4ICA4eFBEUHh4eHh4eHh4eHh4eHh4eHh4e"
        "Hh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh7_wAARCAADAAQDASIAAhEBAxEB_8QAFQABAQAAAAAA"
        "AAAAAAAAAAAAAAX_xAAUEAEAAAAAAAAAAAAAAAAAAAAA_8QAFQEBAQAAAAAAAAAAAAAAAAAAAwf_xAAUEQEA"
        "AAAAAAAAAAAAAAAAAAAA_9oADAMBAAIRAxEAPwCEAuBn_9k"
    )
    image = dict(hash=encode(digest(decode(jpg))), size=len(decode(jpg)))
    gallery = dict(server=server, revision=1, images=[image],
                   display=dict(slides=[image["hash"], "aurora"], seconds=30, since=clock, shade=10))
    controls += [
        dict(t="ping", nonce=int.from_bytes(b"dTwal001", "big")),
        dict(t="wall", frame=dict(kind="propose", serial=9, image=image)),
        dict(t="wall", frame=dict(kind="get", request=47, hash=image["hash"], serial=9)),
        dict(t="wall", frame=dict(kind="chunk", request=47, offset=0, data=jpg)),
        dict(t="wall", frame=dict(kind="review", seen=9, pending=[9])),
        dict(t="wall", frame=dict(kind="catalog", update=sign(owner, "wall-gallery", gallery))),
        dict(t="wall", frame=dict(kind="have", revision=1, available=1)),
        dict(t="wall", frame=dict(kind="review", seen=9, pending=[])),
    ]
    voice = struct.pack(">BIQQQ", 1, room, 0, seq, clock) + decode(OPUS)
    header = struct.pack(">BIQQQQ", 2, room, stream, epoch, seq, clock)
    clear = struct.pack(">BI", 1, len(decode(INIT))) + decode(INIT) + decode(PICTURE)
    iv = struct.pack(">IQ", 0, seq)
    packet = header + ChaCha20Poly1305(secret).encrypt(iv, clear, header)
    signed = guest.sign(message("video", digest(bytes.fromhex(server) + packet)))
    return dict(
        draft=1, warning="Public test keys. Never deploy or reuse.",
        server=server, device=device, short_id=user, message_id=mid,
        fingerprint=fingerprint, invitation=invite,
        noise=noise_fixture(owner, guest, enroll), control=controls,
        voice=encode(voice), video=encode(packet + signed),
        flv_init=INIT, flv_frame=PICTURE,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    raw = (json.dumps(vectors(), ensure_ascii=False, indent=2) + "\n").encode()
    if args.write:
        TARGET.write_bytes(raw)
    check(TARGET.read_bytes() == raw)
    print("OK: identical draft 1 test vectors")
